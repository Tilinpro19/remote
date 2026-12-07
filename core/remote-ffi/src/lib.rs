use remote_core::domain::{
    DeviceKind, DiscoveredDevice, DiscoverySource, HapticFeedback, IrTransmitter, RemoteCommand,
    RemoteError, SecureStorage,
};
use remote_core::engine::RemoteEngine;
use remote_core::vault::{export_portable_keys, import_portable_keys, PortableKeys};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::runtime::Runtime;

uniffi::setup_scaffolding!();

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum FfiError {
    #[error("{message}")]
    Failure { message: String },
}

impl From<RemoteError> for FfiError {
    fn from(e: RemoteError) -> Self {
        Self::Failure {
            message: e.to_string(),
        }
    }
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiDeviceProfile {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub mac_address: Option<String>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub has_pairing_token: bool,
    pub pinned_certificate_sha256: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct FfiTelemetry {
    pub active_device_id: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub ping_latency_ms: Option<u32>,
    pub tofu_fingerprint: Option<String>,
    pub last_wol_result: Option<String>,
    pub pairing_status: String,
}

#[uniffi::export(callback_interface)]
pub trait IrTransmitterCallback: Send + Sync {
    fn has_ir_emitter(&self) -> bool;
    fn transmit(&self, frequency_hz: u32, pattern_us: Vec<u32>) -> Result<(), FfiError>;
}

#[uniffi::export(callback_interface)]
pub trait HapticFeedbackCallback: Send + Sync {
    fn perform_click(&self, heavy: bool);
    fn perform_error(&self);
}

#[uniffi::export(callback_interface)]
pub trait SecureStorageCallback: Send + Sync {
    fn encrypt(&self, plain: String) -> Result<String, FfiError>;
    fn decrypt(&self, stored: String) -> Result<String, FfiError>;
}

struct IrBridge(Box<dyn IrTransmitterCallback>);
impl IrTransmitter for IrBridge {
    fn has_ir_emitter(&self) -> bool {
        self.0.has_ir_emitter()
    }
    fn transmit(&self, frequency_hz: u32, pattern_us: Vec<u32>) -> Result<(), RemoteError> {
        self.0
            .transmit(frequency_hz, pattern_us)
            .map_err(|e| RemoteError::HardwareUnavailable(e.to_string()))
    }
}

struct HapticBridge(Box<dyn HapticFeedbackCallback>);
impl HapticFeedback for HapticBridge {
    fn perform_click(&self, heavy: bool) {
        self.0.perform_click(heavy);
    }
    fn perform_error(&self) {
        self.0.perform_error();
    }
}

struct SecureBridge(Box<dyn SecureStorageCallback>);
impl SecureStorage for SecureBridge {
    fn encrypt(&self, plain: String) -> Result<String, RemoteError> {
        self.0
            .encrypt(plain)
            .map_err(|e| RemoteError::Storage(e.to_string()))
    }
    fn decrypt(&self, stored: String) -> Result<String, RemoteError> {
        self.0
            .decrypt(stored)
            .map_err(|e| RemoteError::Storage(e.to_string()))
    }
}

#[derive(uniffi::Object)]
pub struct RemoteCoreFfi {
    runtime: Runtime,
    engine: RemoteEngine,
}

#[uniffi::export]
impl RemoteCoreFfi {
    #[uniffi::constructor]
    pub fn new(
        db_path: String,
        installation_id: String,
        ir_callback: Option<Box<dyn IrTransmitterCallback>>,
        haptic_callback: Option<Box<dyn HapticFeedbackCallback>>,
        secure_callback: Option<Box<dyn SecureStorageCallback>>,
    ) -> Result<Arc<Self>, FfiError> {
        let runtime = Runtime::new().map_err(|e| FfiError::Failure {
            message: e.to_string(),
        })?;
        let ir = ir_callback.map(|cb| Arc::new(IrBridge(cb)) as Arc<dyn IrTransmitter>);
        let haptics = haptic_callback.map(|cb| Arc::new(HapticBridge(cb)) as Arc<dyn HapticFeedback>);
        let secure = secure_callback.map(|cb| Arc::new(SecureBridge(cb)) as Arc<dyn SecureStorage>);
        let engine = RemoteEngine::open(&db_path, installation_id, ir, haptics, secure)?;
        Ok(Arc::new(Self { runtime, engine }))
    }

    pub fn list_devices(&self) -> Result<Vec<FfiDeviceProfile>, FfiError> {
        let list = self.engine.list_devices()?;
        Ok(list
            .into_iter()
            .map(|d| FfiDeviceProfile {
                id: d.id.clone(),
                name: d.name.clone(),
                kind: d.kind.as_db_str().to_string(),
                host: d.lan_host().map(str::to_string),
                port: d.lan_port(),
                mac_address: d.mac_address.as_ref().map(|m| m.as_str().to_string()),
                model: d.model,
                serial_number: d.serial_number,
                has_pairing_token: d.pairing_token.is_some(),
                pinned_certificate_sha256: d.pinned_certificate_sha256,
            })
            .collect())
    }

    pub fn add_lan_device(
        &self,
        name: String,
        kind: String,
        host: String,
        port: u16,
        mac_address: Option<String>,
        serial_number: Option<String>,
    ) -> Result<String, FfiError> {
        let parsed_kind = DeviceKind::from_db_str(&kind).ok_or_else(|| FfiError::Failure {
            message: format!("Tipo de dispositivo inválido: {kind}"),
        })?;
        let discovered = DiscoveredDevice {
            host,
            name,
            kind: Some(parsed_kind),
            port: Some(port),
            model: None,
            mac_address,
            serial_number,
            service_ids: HashSet::new(),
            sources: HashSet::from([DiscoverySource::Ssdp]),
        };
        let saved = self
            .runtime
            .block_on(self.engine.add_or_relocate_discovered(&discovered))?;
        Ok(saved.id)
    }

    pub fn select_device(&self, profile_id: String) -> Result<(), FfiError> {
        self.runtime.block_on(self.engine.select_device(&profile_id))?;
        Ok(())
    }

    pub fn connect_active(&self) -> Result<(), FfiError> {
        self.runtime.block_on(self.engine.connect_active())?;
        Ok(())
    }

    pub fn send_command_json(&self, command_json: String) -> Result<(), FfiError> {
        let cmd: RemoteCommand =
            serde_json::from_str(&command_json).map_err(|e| FfiError::Failure {
                message: e.to_string(),
            })?;
        self.runtime.block_on(self.engine.send_command(cmd))?;
        Ok(())
    }

    pub fn wake_active(&self) -> Result<(), FfiError> {
        self.runtime.block_on(self.engine.wake_active())?;
        Ok(())
    }

    pub fn set_foreground(&self, foreground: bool) {
        self.engine.set_foreground(foreground);
    }

    pub fn migrate_room_database(&self, room_db_path: String) -> Result<u32, FfiError> {
        let count = self.engine.store().migrate_from_room_db(room_db_path)?;
        Ok(count as u32)
    }

    pub fn telemetry(&self) -> FfiTelemetry {
        let t = self.runtime.block_on(self.engine.telemetry());
        FfiTelemetry {
            active_device_id: t.active_device_id,
            host: t.host,
            port: t.port,
            ping_latency_ms: t.ping_latency_ms,
            tofu_fingerprint: t.tofu_fingerprint,
            last_wol_result: t.last_wol_result,
            pairing_status: t.pairing_status,
        }
    }
}

#[uniffi::export]
pub fn export_key_bundle(
    android_tv_pkcs12: Option<Vec<u8>>,
    fire_tv_adb_pkcs8: Option<Vec<u8>>,
    passphrase: String,
) -> Result<Vec<u8>, FfiError> {
    let keys = PortableKeys {
        android_tv_pkcs12,
        fire_tv_adb_pkcs8,
    };
    Ok(export_portable_keys(&keys, &passphrase)?)
}

#[uniffi::export]
pub fn import_key_bundle(bundle: Vec<u8>, passphrase: String) -> Result<String, FfiError> {
    let keys = import_portable_keys(&bundle, &passphrase)?;
    Ok(serde_json::json!({
        "has_android_tv": keys.android_tv_pkcs12.is_some(),
        "has_fire_tv": keys.fire_tv_adb_pkcs8.is_some()
    })
    .to_string())
}
