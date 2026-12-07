use crate::adapters::RemoteAdapter;
use crate::domain::{
    ConnectionState, DeviceProfile, DeviceTransport, RemoteCapability, RemoteCommand, RemoteError,
};
use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use md5::{Digest as Md5Digest, Md5};
use serde_json::json;
use std::collections::HashSet;
use std::sync::RwLock;
use std::time::Duration;

fn require_lan(profile: &DeviceProfile) -> Result<(String, u16), RemoteError> {
    match &profile.transport {
        DeviceTransport::Lan { host, port } => Ok((host.clone(), *port)),
        _ => Err(RemoteError::Protocol("Adaptador HTTP requiere DeviceTransport::Lan".into())),
    }
}

fn lan_http_client() -> Result<reqwest::Client, RemoteError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .danger_accept_invalid_certs(true)
        .build()
        .map_err(|e| RemoteError::Protocol(e.to_string()))
}

// ============================================================================
// 5. Sony Bravia (IRCC-IP SOAP + PSK)
// ============================================================================

pub struct SonyBraviaAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    http: reqwest::Client,
}

impl SonyBraviaAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            http: lan_http_client()?,
        })
    }

    pub fn ircc_code(cmd: &RemoteCommand) -> Option<&'static str> {
        match cmd {
            RemoteCommand::Power => Some("AAAAAQAAAAEAAAAVAw=="),
            RemoteCommand::VolumeUp => Some("AAAAAQAAAAEAAAASAw=="),
            RemoteCommand::VolumeDown => Some("AAAAAQAAAAEAAAATAw=="),
            RemoteCommand::Mute => Some("AAAAAQAAAAEAAAAUAw=="),
            RemoteCommand::ChannelUp => Some("AAAAAQAAAAEAAAAQAw=="),
            RemoteCommand::ChannelDown => Some("AAAAAQAAAAEAAAARAw=="),
            RemoteCommand::DpadUp => Some("AAAAAQAAAAEAAAB0Aw=="),
            RemoteCommand::DpadDown => Some("AAAAAQAAAAEAAAB1Aw=="),
            RemoteCommand::DpadLeft => Some("AAAAAQAAAAEAAAA0Aw=="),
            RemoteCommand::DpadRight => Some("AAAAAQAAAAEAAAAzAw=="),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some("AAAAAQAAAAEAAABlAw=="),
            RemoteCommand::Back => Some("AAAAAgAAAJcAAAAjAw=="),
            RemoteCommand::Home => Some("AAAAAQAAAAEAAABgAw=="),
            RemoteCommand::Input => Some("AAAAAQAAAAEAAAAlAw=="),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for SonyBraviaAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation, RemoteCapability::Channels, RemoteCapability::InputSource])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::ircc_code(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let code = Self::ircc_code(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        let psk = self.profile.read().unwrap().pairing_token.clone().unwrap_or_default();
        let soap = format!(
            "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:X_SendIRCC xmlns:u=\"urn:schemas-sony-com:service:IRCC:1\"><IRCCCode>{code}</IRCCCode></u:X_SendIRCC></s:Body></s:Envelope>"
        );
        let url = format!("http://{}:{}/sony/IRCC", self.host, self.port);
        let resp = self.http.post(&url)
            .header("X-Auth-PSK", psk)
            .header("SOAPACTION", "\"urn:schemas-sony-com:service:IRCC:1#X_SendIRCC\"")
            .header("Content-Type", "text/xml; charset=UTF-8")
            .body(soap)
            .send()
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if !resp.status().is_success() {
            return Err(RemoteError::Protocol(format!("Sony IRCC HTTP {}", resp.status())));
        }
        Ok(())
    }
}

// ============================================================================
// 6. Vizio SmartCast (REST HTTPS + AUTH token)
// ============================================================================

pub struct VizioAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    http: reqwest::Client,
}

impl VizioAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            http: lan_http_client()?,
        })
    }

    pub fn key_codes(cmd: &RemoteCommand) -> Option<(u32, u32)> {
        match cmd {
            RemoteCommand::Power => Some((11, 2)),
            RemoteCommand::PowerOn => Some((11, 1)),
            RemoteCommand::PowerOff => Some((11, 0)),
            RemoteCommand::VolumeUp => Some((5, 1)),
            RemoteCommand::VolumeDown => Some((5, 0)),
            RemoteCommand::Mute => Some((5, 4)),
            RemoteCommand::ChannelUp => Some((8, 1)),
            RemoteCommand::ChannelDown => Some((8, 0)),
            RemoteCommand::DpadUp => Some((3, 8)),
            RemoteCommand::DpadDown => Some((3, 0)),
            RemoteCommand::DpadLeft => Some((3, 1)),
            RemoteCommand::DpadRight => Some((3, 7)),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some((3, 2)),
            RemoteCommand::Back => Some((4, 0)),
            RemoteCommand::Home => Some((4, 3)),
            RemoteCommand::Input => Some((7, 1)),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for VizioAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation, RemoteCapability::Channels, RemoteCapability::InputSource])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::key_codes(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let (codeset, code) = Self::key_codes(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        let auth = self.profile.read().unwrap().pairing_token.clone().unwrap_or_default();
        let url = format!("https://{}:{}/key_command/", self.host, self.port);
        let body = json!({ "KEYLIST": [{ "CODESET": codeset, "CODE": code, "ACTION": "KEYPRESS" }] });
        let resp = self.http.put(&url)
            .header("AUTH", auth)
            .json(&body)
            .send()
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if !resp.status().is_success() {
            return Err(RemoteError::Protocol(format!("Vizio HTTP {}", resp.status())));
        }
        Ok(())
    }
}

// ============================================================================
// 7. Philips JointSpace (REST + HTTP Digest Auth)
// ============================================================================

pub fn compute_digest_header(
    username: &str,
    password: &str,
    method: &str,
    uri: &str,
    realm: &str,
    nonce: &str,
) -> String {
    let ha1 = format!("{:x}", Md5::digest(format!("{username}:{realm}:{password}").as_bytes()));
    let ha2 = format!("{:x}", Md5::digest(format!("{method}:{uri}").as_bytes()));
    let response = format!("{:x}", Md5::digest(format!("{ha1}:{nonce}:{ha2}").as_bytes()));
    format!("Digest username=\"{username}\", realm=\"{realm}\", nonce=\"{nonce}\", uri=\"{uri}\", response=\"{response}\"")
}

pub struct PhilipsJointSpaceAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    http: reqwest::Client,
}

impl PhilipsJointSpaceAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            http: lan_http_client()?,
        })
    }

    pub fn map_key(cmd: &RemoteCommand) -> Option<&'static str> {
        match cmd {
            RemoteCommand::Power | RemoteCommand::PowerOff => Some("Standby"),
            RemoteCommand::VolumeUp => Some("VolumeUp"),
            RemoteCommand::VolumeDown => Some("VolumeDown"),
            RemoteCommand::Mute => Some("Mute"),
            RemoteCommand::ChannelUp => Some("ChannelStepUp"),
            RemoteCommand::ChannelDown => Some("ChannelStepDown"),
            RemoteCommand::DpadUp => Some("CursorUp"),
            RemoteCommand::DpadDown => Some("CursorDown"),
            RemoteCommand::DpadLeft => Some("CursorLeft"),
            RemoteCommand::DpadRight => Some("CursorRight"),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some("Confirm"),
            RemoteCommand::Back => Some("Back"),
            RemoteCommand::Home => Some("Home"),
            RemoteCommand::Input => Some("Source"),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for PhilipsJointSpaceAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation, RemoteCapability::Channels, RemoteCapability::InputSource])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::map_key(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let key = Self::map_key(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        let scheme = if self.port == 1925 { "http" } else { "https" };
        let url = format!("{scheme}://{}:{}/6/input/key", self.host, self.port);
        let resp = self.http.post(&url)
            .json(&json!({ "key": key }))
            .send()
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if !resp.status().is_success() {
            return Err(RemoteError::Protocol(format!("Philips HTTP {}", resp.status())));
        }
        Ok(())
    }
}

// ============================================================================
// 8. Kodi (JSON-RPC 2.0 sobre HTTP)
// ============================================================================

pub struct KodiAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    http: reqwest::Client,
}

impl KodiAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            http: lan_http_client()?,
        })
    }

    pub fn rpc_method(cmd: &RemoteCommand) -> Option<(&'static str, serde_json::Value)> {
        match cmd {
            RemoteCommand::DpadUp => Some(("Input.Up", json!({}))),
            RemoteCommand::DpadDown => Some(("Input.Down", json!({}))),
            RemoteCommand::DpadLeft => Some(("Input.Left", json!({}))),
            RemoteCommand::DpadRight => Some(("Input.Right", json!({}))),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some(("Input.Select", json!({}))),
            RemoteCommand::Back => Some(("Input.Back", json!({}))),
            RemoteCommand::Home => Some(("Input.Home", json!({}))),
            RemoteCommand::Info => Some(("Input.Info", json!({}))),
            RemoteCommand::VolumeUp => Some(("Application.SetVolume", json!({ "volume": "increment" }))),
            RemoteCommand::VolumeDown => Some(("Application.SetVolume", json!({ "volume": "decrement" }))),
            RemoteCommand::Mute => Some(("Application.SetMute", json!({ "mute": "toggle" }))),
            RemoteCommand::PlayPause => Some(("Player.PlayPause", json!({ "playerid": 1 }))),
            RemoteCommand::Stop => Some(("Player.Stop", json!({ "playerid": 1 }))),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for KodiAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Volume, RemoteCapability::Navigation, RemoteCapability::Media, RemoteCapability::TextInput])
    }
    fn supports(&self, command: &RemoteCommand) -> bool {
        matches!(command, RemoteCommand::Text { .. }) || Self::rpc_method(command).is_some()
    }
    async fn connect(&self) -> Result<(), RemoteError> {
        let url = format!("http://{}:{}/jsonrpc", self.host, self.port);
        let mut req = self.http.post(&url).json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "JSONRPC.Ping" }));
        if let Some(creds) = self.profile.read().unwrap().pairing_token.clone() {
            req = req.header("Authorization", format!("Basic {}", B64.encode(creds.as_bytes())));
        }
        let resp = req.send().await.map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if resp.status().is_success() {
            *self.state.write().unwrap() = ConnectionState::Connected;
            Ok(())
        } else {
            Err(RemoteError::Protocol(format!("Kodi HTTP {}", resp.status())))
        }
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let (method, params) = match &command {
            RemoteCommand::Text { text } => ("Input.SendText", json!({ "text": text, "done": true })),
            _ => Self::rpc_method(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?,
        };
        let url = format!("http://{}:{}/jsonrpc", self.host, self.port);
        let mut req = self.http.post(&url).json(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }));
        if let Some(creds) = self.profile.read().unwrap().pairing_token.clone() {
            req = req.header("Authorization", format!("Basic {}", B64.encode(creds.as_bytes())));
        }
        let resp = req.send().await.map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if !resp.status().is_success() {
            return Err(RemoteError::Protocol(format!("Kodi HTTP {}", resp.status())));
        }
        Ok(())
    }
}

// ============================================================================
// 9. Panasonic Viera (SOAP X_SendKey en puerto 55000)
// ============================================================================

pub struct PanasonicVieraAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    http: reqwest::Client,
}

impl PanasonicVieraAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            http: lan_http_client()?,
        })
    }

    pub fn map_key(cmd: &RemoteCommand) -> Option<&'static str> {
        match cmd {
            RemoteCommand::Power => Some("NRC_POWER-ONOFF"),
            RemoteCommand::VolumeUp => Some("NRC_VOLUP-ONOFF"),
            RemoteCommand::VolumeDown => Some("NRC_VOLDOWN-ONOFF"),
            RemoteCommand::Mute => Some("NRC_MUTE-ONOFF"),
            RemoteCommand::ChannelUp => Some("NRC_CH_UP-ONOFF"),
            RemoteCommand::ChannelDown => Some("NRC_CH_DOWN-ONOFF"),
            RemoteCommand::DpadUp => Some("NRC_UP-ONOFF"),
            RemoteCommand::DpadDown => Some("NRC_DOWN-ONOFF"),
            RemoteCommand::DpadLeft => Some("NRC_LEFT-ONOFF"),
            RemoteCommand::DpadRight => Some("NRC_RIGHT-ONOFF"),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some("NRC_ENTER-ONOFF"),
            RemoteCommand::Back => Some("NRC_RETURN-ONOFF"),
            RemoteCommand::Home => Some("NRC_HOME-ONOFF"),
            RemoteCommand::Input => Some("NRC_CHG_INPUT-ONOFF"),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for PanasonicVieraAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Navigation, RemoteCapability::Channels, RemoteCapability::InputSource])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::map_key(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connected;
        Ok(())
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let key = Self::map_key(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        let soap = format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:X_SendKey xmlns:u=\"urn:panasonic-com:service:p00NetworkControl:1\"><X_KeyEvent>{key}</X_KeyEvent></u:X_SendKey></s:Body></s:Envelope>"
        );
        let url = format!("http://{}:{}/nrc/control_0", self.host, self.port);
        let resp = self.http.post(&url)
            .header("SOAPACTION", "\"urn:panasonic-com:service:p00NetworkControl:1#X_SendKey\"")
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .body(soap)
            .send()
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if !resp.status().is_success() {
            return Err(RemoteError::Protocol(format!("Viera HTTP {}", resp.status())));
        }
        Ok(())
    }
}

// ============================================================================
// 10. Yamaha MusicCast (YXC REST GET)
// ============================================================================

pub struct YamahaMusicCastAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    http: reqwest::Client,
}

impl YamahaMusicCastAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            http: lan_http_client()?,
        })
    }

    pub fn endpoint(cmd: &RemoteCommand) -> Option<&'static str> {
        match cmd {
            RemoteCommand::Power => Some("/YamahaExtendedControl/v1/main/setPower?power=toggle"),
            RemoteCommand::PowerOn => Some("/YamahaExtendedControl/v1/main/setPower?power=on"),
            RemoteCommand::PowerOff => Some("/YamahaExtendedControl/v1/main/setPower?power=standby"),
            RemoteCommand::VolumeUp => Some("/YamahaExtendedControl/v1/main/setVolume?volume=up"),
            RemoteCommand::VolumeDown => Some("/YamahaExtendedControl/v1/main/setVolume?volume=down"),
            RemoteCommand::Mute => Some("/YamahaExtendedControl/v1/main/setMute?enable=true"),
            RemoteCommand::Play => Some("/YamahaExtendedControl/v1/netusb/setPlayback?playback=play"),
            RemoteCommand::Pause => Some("/YamahaExtendedControl/v1/netusb/setPlayback?playback=pause"),
            RemoteCommand::Stop => Some("/YamahaExtendedControl/v1/netusb/setPlayback?playback=stop"),
            RemoteCommand::Next => Some("/YamahaExtendedControl/v1/netusb/setPlayback?playback=next"),
            RemoteCommand::Previous => Some("/YamahaExtendedControl/v1/netusb/setPlayback?playback=previous"),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for YamahaMusicCastAdapter {
    fn profile(&self) -> DeviceProfile { self.profile.read().unwrap().clone() }
    fn state(&self) -> ConnectionState { self.state.read().unwrap().clone() }
    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([RemoteCapability::Power, RemoteCapability::Volume, RemoteCapability::Media])
    }
    fn supports(&self, command: &RemoteCommand) -> bool { Self::endpoint(command).is_some() }
    async fn connect(&self) -> Result<(), RemoteError> {
        let url = format!("http://{}:{}/YamahaExtendedControl/v1/system/getDeviceInfo", self.host, self.port);
        let resp = self.http.get(&url).send().await.map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if resp.status().is_success() {
            *self.state.write().unwrap() = ConnectionState::Connected;
            Ok(())
        } else {
            Err(RemoteError::Protocol(format!("Yamaha HTTP {}", resp.status())))
        }
    }
    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let path = Self::endpoint(&command).ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
        let url = format!("http://{}:{}{path}", self.host, self.port);
        let resp = self.http.get(&url).send().await.map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if !resp.status().is_success() {
            return Err(RemoteError::Protocol(format!("Yamaha HTTP {}", resp.status())));
        }
        Ok(())
    }
}
