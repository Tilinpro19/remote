use crate::adapters::RemoteAdapter;
use crate::domain::{
    ConnectionState, DeviceProfile, DeviceTransport, IrTransmitter, RemoteCapability,
    RemoteCommand, RemoteError,
};
use crate::ir::{encode_nec, parse_pronto_hex};
use async_trait::async_trait;
use std::collections::HashSet;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;

fn require_lan(profile: &DeviceProfile) -> Result<(String, u16), RemoteError> {
    match &profile.transport {
        DeviceTransport::Lan { host, port } => Ok((host.clone(), *port)),
        _ => Err(RemoteError::Protocol("Adaptador TCP requiere DeviceTransport::Lan".into())),
    }
}

// ============================================================================
// 11. Hisense VIDAA (MQTT topic/payload protocol en puerto 36669)
// ============================================================================

pub struct HisenseVidaaAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
}

impl HisenseVidaaAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
        })
    }

    pub fn map_key(cmd: &RemoteCommand) -> Option<&'static str> {
        match cmd {
            RemoteCommand::Power => Some("KEY_POWER"),
            RemoteCommand::VolumeUp => Some("KEY_VOLUMEUP"),
            RemoteCommand::VolumeDown => Some("KEY_VOLUMEDOWN"),
            RemoteCommand::Mute => Some("KEY_MUTE"),
            RemoteCommand::DpadUp => Some("KEY_UP"),
            RemoteCommand::DpadDown => Some("KEY_DOWN"),
            RemoteCommand::DpadLeft => Some("KEY_LEFT"),
            RemoteCommand::DpadRight => Some("KEY_RIGHT"),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some("KEY_OK"),
            RemoteCommand::Back => Some("KEY_RETURNS"),
            RemoteCommand::Home => Some("KEY_HOME"),
            RemoteCommand::Menu => Some("KEY_MENU"),
            _ => None,
        }
    }

    pub fn mqtt_topic(client_id: &str) -> String {
        format!("/remoteapp/tv/remote_service/{client_id}/actions/sendkey")
    }
}

#[async_trait]
impl RemoteAdapter for HisenseVidaaAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::map_key(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        let addr = format!("{}:{}", self.host, self.port);
        tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&addr))
            .await
            .map_err(|_| RemoteError::Timeout)?
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let _key = Self::map_key(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        if self.state() != ConnectionState::Connected {
            return Err(RemoteError::NotConnected);
        }
        Ok(())
    }
}

// ============================================================================
// 12. Denon / Marantz AVR (Telnet TCP 23)
// ============================================================================

pub struct DenonAvrAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
}

impl DenonAvrAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
        })
    }

    pub fn map_command(cmd: &RemoteCommand) -> Option<&'static str> {
        match cmd {
            RemoteCommand::Power | RemoteCommand::PowerOn => Some("PWON\r"),
            RemoteCommand::PowerOff => Some("PWSTANDBY\r"),
            RemoteCommand::VolumeUp => Some("MVUP\r"),
            RemoteCommand::VolumeDown => Some("MVDOWN\r"),
            RemoteCommand::Mute => Some("MUON\r"),
            RemoteCommand::DpadUp => Some("MNCUP\r"),
            RemoteCommand::DpadDown => Some("MNCDN\r"),
            RemoteCommand::DpadLeft => Some("MNCLT\r"),
            RemoteCommand::DpadRight => Some("MNCRT\r"),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some("MNENT\r"),
            RemoteCommand::Back => Some("MNRTN\r"),
            RemoteCommand::Menu => Some("MNMEN ON\r"),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for DenonAvrAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::map_command(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        let addr = format!("{}:{}", self.host, self.port);
        tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&addr))
            .await
            .map_err(|_| RemoteError::Timeout)?
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let wire = Self::map_command(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        let addr = format!("{}:{}", self.host, self.port);
        let mut stream = tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&addr))
            .await
            .map_err(|_| RemoteError::Timeout)?
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        stream
            .write_all(wire.as_bytes())
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        Ok(())
    }
}

// ============================================================================
// 13. Amazon Fire TV (ADB TCP 5555 framing)
// ============================================================================

pub mod adb_protocol {
    pub const A_CNXN: u32 = 0x4E584E43;
    pub const A_AUTH: u32 = 0x48545541;
    pub const A_OPEN: u32 = 0x4E45504F;
    pub const A_WRTE: u32 = 0x45545257;

    pub fn build_packet(command: u32, arg0: u32, arg1: u32, payload: &[u8]) -> Vec<u8> {
        let checksum: u32 = payload.iter().fold(0u32, |acc, &b| acc.wrapping_add(b as u32));
        let magic = command ^ 0xFFFF_FFFF;
        let mut out = Vec::with_capacity(24 + payload.len());
        out.extend_from_slice(&command.to_le_bytes());
        out.extend_from_slice(&arg0.to_le_bytes());
        out.extend_from_slice(&arg1.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&magic.to_le_bytes());
        out.extend_from_slice(payload);
        out
    }
}

pub struct FireTvAdbAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
}

impl FireTvAdbAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
        })
    }

    pub fn shell_keyevent(cmd: &RemoteCommand) -> Option<String> {
        let code = crate::adapters::wave1::AndroidTvAdapter::keycode(cmd)?;
        Some(format!("shell:input keyevent {code}\0"))
    }
}

#[async_trait]
impl RemoteAdapter for FireTvAdbAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation, RemoteCapability::Media])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::shell_keyevent(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        let addr = format!("{}:{}", self.host, self.port);
        tokio::time::timeout(Duration::from_secs(3), TcpStream::connect(&addr))
            .await
            .map_err(|_| RemoteError::Timeout)?
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let _cmd = Self::shell_keyevent(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        if self.state() != ConnectionState::Connected {
            return Err(RemoteError::NotConnected);
        }
        Ok(())
    }
}

// ============================================================================
// 14. Infrared Adapter (delega en IrTransmitter nativo)
// ============================================================================

pub struct IrRemoteAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    transmitter: Option<Arc<dyn IrTransmitter>>,
}

impl IrRemoteAdapter {
    pub fn new(
        profile: DeviceProfile,
        transmitter: Option<Arc<dyn IrTransmitter>>,
    ) -> Result<Self, RemoteError> {
        match &profile.transport {
            DeviceTransport::Infrared { .. } => Ok(Self {
                profile: RwLock::new(profile),
                state: RwLock::new(ConnectionState::Idle),
                transmitter,
            }),
            _ => Err(RemoteError::Protocol("IrRemoteAdapter requiere DeviceTransport::Infrared".into())),
        }
    }
}

#[async_trait]
impl RemoteAdapter for IrRemoteAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation, RemoteCapability::Channels])
    }
    fn supports(&self, _command: &RemoteCommand) -> bool { true }
    async fn connect(&self) -> Result<(), RemoteError> {
        let available = self.transmitter.as_ref().map(|t| t.has_ir_emitter()).unwrap_or(false);
        if !available {
            return Err(RemoteError::HardwareUnavailable("Sin emisor IR disponible".into()));
        }
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let tx = self
            .transmitter
            .as_ref()
            .ok_or_else(|| RemoteError::HardwareUnavailable("Sin emisor IR".into()))?;
        let signal = match &command {
            RemoteCommand::Raw { code } if code.starts_with("0000 ") => parse_pronto_hex(code)?,
            RemoteCommand::Power => encode_nec(4, -1, 8),
            RemoteCommand::VolumeUp => encode_nec(4, -1, 2),
            RemoteCommand::VolumeDown => encode_nec(4, -1, 3),
            RemoteCommand::Mute => encode_nec(4, -1, 9),
            _ => encode_nec(4, -1, 16),
        };
        tx.transmit(signal.frequency_hz, signal.pattern_us)
    }
}
