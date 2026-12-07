use crate::adapters::{create_adapter, RemoteAdapter};
use crate::discovery::scan_ssdp;
use crate::domain::{
    ConnectionState, DeviceMatcher, DeviceProfile, DeviceTransport, DiscoveredDevice,
    HapticFeedback, IrTransmitter, MacAddress, RemoteCommand, RemoteError, SecureStorage,
    TelemetrySnapshot,
};
use crate::storage::RemoteStore;
use crate::wol::send_wake_on_lan;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

/// Motor unificado en Rust (`RemoteEngine`) que reemplaza progresivamente a `RemoteControllerManager`
/// en Android e iOS con una única máquina de estados.
pub struct RemoteEngine {
    store: Arc<RemoteStore>,
    installation_id: String,
    ir_transmitter: Option<Arc<dyn IrTransmitter>>,
    haptics: Option<Arc<dyn HapticFeedback>>,
    active: Mutex<Option<Box<dyn RemoteAdapter>>>,
    active_profile: RwLock<Option<DeviceProfile>>,
    last_ping_ms: RwLock<Option<u32>>,
    last_wol_result: RwLock<Option<String>>,
    background_grace: Duration,
    is_foreground: RwLock<bool>,
}

impl RemoteEngine {
    pub fn open(
        db_path: impl AsRef<Path>,
        installation_id: String,
        ir_transmitter: Option<Arc<dyn IrTransmitter>>,
        haptics: Option<Arc<dyn HapticFeedback>>,
        secure_storage: Option<Arc<dyn SecureStorage>>,
    ) -> Result<Self, RemoteError> {
        let store = Arc::new(RemoteStore::open(db_path, secure_storage)?);
        Ok(Self {
            store,
            installation_id,
            ir_transmitter,
            haptics,
            active: Mutex::new(None),
            active_profile: RwLock::new(None),
            last_ping_ms: RwLock::new(None),
            last_wol_result: RwLock::new(None),
            background_grace: Duration::from_secs(20),
            is_foreground: RwLock::new(true),
        })
    }

    pub fn open_in_memory(
        installation_id: String,
        ir_transmitter: Option<Arc<dyn IrTransmitter>>,
        haptics: Option<Arc<dyn HapticFeedback>>,
        secure_storage: Option<Arc<dyn SecureStorage>>,
    ) -> Result<Self, RemoteError> {
        let store = Arc::new(RemoteStore::open_in_memory(secure_storage)?);
        Ok(Self {
            store,
            installation_id,
            ir_transmitter,
            haptics,
            active: Mutex::new(None),
            active_profile: RwLock::new(None),
            last_ping_ms: RwLock::new(None),
            last_wol_result: RwLock::new(None),
            background_grace: Duration::from_secs(20),
            is_foreground: RwLock::new(true),
        })
    }

    pub fn store(&self) -> &RemoteStore {
        &self.store
    }

    pub fn list_devices(&self) -> Result<Vec<DeviceProfile>, RemoteError> {
        self.store.list_devices()
    }

    pub async fn add_or_relocate_discovered(
        &self,
        discovered: &DiscoveredDevice,
    ) -> Result<DeviceProfile, RemoteError> {
        let kind = discovered
            .kind
            .ok_or_else(|| RemoteError::UnsupportedDevice(discovered.host.clone()))?;
        let port = discovered
            .port
            .or_else(|| kind.default_control_port())
            .ok_or_else(|| RemoteError::UnsupportedDevice(format!("{kind:?}")))?;

        let saved = self.store.list_devices()?;
        let parsed_mac = discovered.mac_address.as_deref().and_then(MacAddress::parse);
        let stable_serial = discovered
            .serial_number
            .clone()
            .or_else(|| DeviceMatcher::extract_stable_ids(discovered).into_iter().next());

        let profile = if let Some(existing) = DeviceMatcher::find_match(discovered, &saved) {
            let mut updated = existing.clone();
            if let DeviceTransport::Lan { port: existing_port, .. } = updated.transport {
                updated.transport = DeviceTransport::Lan {
                    host: discovered.host.clone(),
                    port: existing_port,
                };
            }
            if updated.mac_address.is_none() {
                updated.mac_address = parsed_mac;
            }
            if updated.serial_number.is_none() {
                updated.serial_number = stable_serial;
            }
            updated
        } else {
            let mut p = DeviceProfile::new_lan(&discovered.name, kind, &discovered.host, port);
            p.mac_address = parsed_mac;
            p.model = discovered.model.clone();
            p.serial_number = stable_serial;
            p
        };

        self.store.upsert_device(&profile)?;
        self.select_device(&profile.id).await?;
        Ok(profile)
    }

    pub async fn select_device(&self, profile_id: &str) -> Result<(), RemoteError> {
        let profile = self
            .store
            .get_device(profile_id)?
            .ok_or_else(|| RemoteError::Storage(format!("Perfil inexistente: {profile_id}")))?;
        let mut active = self.active.lock().await;
        if let Some(prev) = active.take() {
            let _ = prev.disconnect().await;
        }
        let adapter = create_adapter(
            profile.clone(),
            self.installation_id.clone(),
            self.ir_transmitter.clone(),
        )?;
        *self.active_profile.write().unwrap() = Some(profile);
        *active = Some(adapter);
        Ok(())
    }

    pub async fn connect_active(&self) -> Result<(), RemoteError> {
        let active = self.active.lock().await;
        let adapter = active.as_ref().ok_or(RemoteError::NoActiveDevice)?;
        let start = Instant::now();
        let res = adapter.connect().await;
        if res.is_ok() {
            *self.last_ping_ms.write().unwrap() = Some(start.elapsed().as_millis() as u32);
            let updated = adapter.profile();
            let _ = self.store.upsert_device(&updated);
            *self.active_profile.write().unwrap() = Some(updated);
        }
        res
    }

    pub async fn send_command(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        if let Some(h) = &self.haptics {
            h.perform_click(command.can_wake_device());
        }
        let active = self.active.lock().await;
        let adapter = active.as_ref().ok_or(RemoteError::NoActiveDevice)?;
        let res = adapter.send(command).await;
        if res.is_err() {
            if let Some(h) = &self.haptics {
                h.perform_error();
            }
        }
        res
    }

    pub async fn wake_active(&self) -> Result<(), RemoteError> {
        let profile = self
            .active_profile
            .read()
            .unwrap()
            .clone()
            .ok_or(RemoteError::NoActiveDevice)?;
        let mac = profile
            .mac_address
            .as_ref()
            .ok_or_else(|| RemoteError::Protocol("El dispositivo no tiene dirección MAC guardada".into()))?;
        let res = send_wake_on_lan(mac, profile.lan_host()).await;
        let status = match &res {
            Ok(()) => format!("Magic packet enviado a {mac}"),
            Err(e) => format!("Error WoL: {e}"),
        };
        *self.last_wol_result.write().unwrap() = Some(status);
        res
    }

    pub async fn discover_lan(&self, window_ms: u64) -> Result<Vec<DiscoveredDevice>, RemoteError> {
        scan_ssdp(Duration::from_millis(window_ms)).await
    }

    pub fn set_foreground(&self, foreground: bool) {
        *self.is_foreground.write().unwrap() = foreground;
    }

    pub fn background_grace(&self) -> Duration {
        self.background_grace
    }

    pub async fn connection_state(&self) -> ConnectionState {
        let active = self.active.lock().await;
        active
            .as_ref()
            .map(|a| a.state())
            .unwrap_or(ConnectionState::Idle)
    }

    pub async fn telemetry(&self) -> TelemetrySnapshot {
        let profile = self.active_profile.read().unwrap().clone();
        let state = self.connection_state().await;
        let pairing_status = match (&state, profile.as_ref().and_then(|p| p.pairing_token.as_ref())) {
            (ConnectionState::AwaitingPairing { .. }, _) => "Esperando confirmación / PIN".into(),
            (ConnectionState::Connected, Some(_)) => "Emparejado (token activo)".into(),
            (ConnectionState::Connected, None) => "Conectado (sin token)".into(),
            (_, Some(_)) => "Token guardado".into(),
            _ => "Sin emparejar".into(),
        };
        TelemetrySnapshot {
            active_device_id: profile.as_ref().map(|p| p.id.clone()),
            host: profile.as_ref().and_then(|p| p.lan_host().map(str::to_string)),
            port: profile.as_ref().and_then(|p| p.lan_port()),
            ping_latency_ms: *self.last_ping_ms.read().unwrap(),
            tofu_fingerprint: profile.as_ref().and_then(|p| p.pinned_certificate_sha256.clone()),
            last_wol_result: self.last_wol_result.read().unwrap().clone(),
            pairing_status,
        }
    }
}
