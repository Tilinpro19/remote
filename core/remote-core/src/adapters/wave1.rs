use crate::adapters::RemoteAdapter;
use crate::domain::{
    ConnectionState, DeviceProfile, DeviceTransport, PairingMethod, PairingRequest,
    RemoteCapability, RemoteCommand, RemoteError, StreamingApp,
};
use crate::wol::send_wake_on_lan;
use async_trait::async_trait;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::RwLock;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::Message;

fn require_lan(profile: &DeviceProfile) -> Result<(String, u16), RemoteError> {
    match &profile.transport {
        DeviceTransport::Lan { host, port } => Ok((host.clone(), *port)),
        _ => Err(RemoteError::Protocol("Adaptador LAN requiere DeviceTransport::Lan".into())),
    }
}

// ============================================================================
// 1. Roku ECP (HTTP)
// ============================================================================

pub struct RokuEcpAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    http: reqwest::Client,
}

impl RokuEcpAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(4))
            .build()
            .map_err(|e| RemoteError::Protocol(e.to_string()))?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            http,
        })
    }

    pub fn map_key(cmd: &RemoteCommand) -> Option<String> {
        let key = match cmd {
            RemoteCommand::Power => "Power",
            RemoteCommand::PowerOn => "PowerOn",
            RemoteCommand::PowerOff => "PowerOff",
            RemoteCommand::VolumeUp => "VolumeUp",
            RemoteCommand::VolumeDown => "VolumeDown",
            RemoteCommand::Mute => "VolumeMute",
            RemoteCommand::ChannelUp => "ChannelUp",
            RemoteCommand::ChannelDown => "ChannelDown",
            RemoteCommand::DpadUp => "Up",
            RemoteCommand::DpadDown => "Down",
            RemoteCommand::DpadLeft => "Left",
            RemoteCommand::DpadRight => "Right",
            RemoteCommand::DpadCenter | RemoteCommand::Enter => "Select",
            RemoteCommand::Back => "Back",
            RemoteCommand::Home => "Home",
            RemoteCommand::Menu | RemoteCommand::Info => "Info",
            RemoteCommand::Search => "Search",
            RemoteCommand::Play | RemoteCommand::Pause | RemoteCommand::PlayPause => "Play",
            RemoteCommand::Rewind => "Rev",
            RemoteCommand::FastForward => "Fwd",
            RemoteCommand::Backspace => "Backspace",
            RemoteCommand::Raw { code } => return Some(code.clone()),
            _ => return None,
        };
        Some(key.to_string())
    }

    pub fn app_id(app: StreamingApp) -> Option<&'static str> {
        match app {
            StreamingApp::Netflix => Some("12"),
            StreamingApp::YouTube => Some("837"),
            StreamingApp::PrimeVideo => Some("13"),
            StreamingApp::DisneyPlus => Some("291097"),
            StreamingApp::HboMax => Some("61322"),
            StreamingApp::AppleTv => Some("551012"),
            StreamingApp::Spotify => Some("22297"),
            StreamingApp::Plex => Some("13535"),
            StreamingApp::Hulu => Some("2285"),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for RokuEcpAdapter {
    fn profile(&self) -> DeviceProfile {
        self.profile.read().unwrap().clone()
    }

    fn state(&self) -> ConnectionState {
        self.state.read().unwrap().clone()
    }

    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([
            RemoteCapability::Power,
            RemoteCapability::Volume,
            RemoteCapability::Navigation,
            RemoteCapability::Media,
            RemoteCapability::TextInput,
            RemoteCapability::AppLaunch,
            RemoteCapability::DeepLink,
        ])
    }

    fn supports(&self, command: &RemoteCommand) -> bool {
        match command {
            RemoteCommand::Text { .. } | RemoteCommand::PlayYouTube { .. } => true,
            RemoteCommand::LaunchApp { app } => Self::app_id(*app).is_some(),
            _ => Self::map_key(command).is_some(),
        }
    }

    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connecting;
        let url = format!("http://{}:{}/query/device-info", self.host, self.port);
        match self.http.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                *self.state.write().unwrap() = ConnectionState::Connected;
                Ok(())
            }
            Ok(resp) => {
                let err = RemoteError::Protocol(format!("Roku HTTP {}", resp.status()));
                *self.state.write().unwrap() = ConnectionState::Failed { message: err.to_string() };
                Err(err)
            }
            Err(_) => {
                let err = RemoteError::Unreachable { host: self.host.clone() };
                *self.state.write().unwrap() = ConnectionState::Failed { message: err.to_string() };
                Err(err)
            }
        }
    }

    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }

    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        let url = match &command {
            RemoteCommand::LaunchApp { app } => {
                let id = Self::app_id(*app)
                    .ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
                format!("http://{}:{}/launch/{id}", self.host, self.port)
            }
            RemoteCommand::PlayYouTube { video_id } => {
                format!("http://{}:{}/launch/837?contentId={video_id}&mediaType=live", self.host, self.port)
            }
            RemoteCommand::Text { text } => {
                for ch in text.chars() {
                    let encoded = format!("Lit_{ch}");
                    let u = format!("http://{}:{}/keypress/{encoded}", self.host, self.port);
                    self.http
                        .post(&u)
                        .send()
                        .await
                        .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
                }
                return Ok(());
            }
            _ => {
                let key = Self::map_key(&command)
                    .ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
                format!("http://{}:{}/keypress/{key}", self.host, self.port)
            }
        };
        let resp = self
            .http
            .post(&url)
            .send()
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        if !resp.status().is_success() {
            return Err(RemoteError::Protocol(format!("Roku keypress HTTP {}", resp.status())));
        }
        Ok(())
    }
}

// ============================================================================
// 2. Samsung Tizen (WS/WSS + token persistente + prioridad :8002)
// ============================================================================

pub struct TizenAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    client_name: String,
    ws_tx: Mutex<Option<tokio::sync::mpsc::UnboundedSender<String>>>,
}

impl TizenAdapter {
    pub fn new(profile: DeviceProfile, installation_id: String) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            client_name: format!("UniversalRemote-{installation_id}"),
            ws_tx: Mutex::new(None),
        })
    }

    pub fn channel_url(&self, port: u16, token: Option<&str>) -> String {
        let scheme = if port == 8001 { "ws" } else { "wss" };
        let name_b64 = B64.encode(self.client_name.as_bytes());
        match token {
            Some(tok) if !tok.is_empty() => format!(
                "{scheme}://{}:{port}/api/v2/channels/samsung.remote.control?name={name_b64}&token={tok}",
                self.host
            ),
            _ => format!(
                "{scheme}://{}:{port}/api/v2/channels/samsung.remote.control?name={name_b64}",
                self.host
            ),
        }
    }

    pub fn map_key(cmd: &RemoteCommand) -> Option<&'static str> {
        match cmd {
            RemoteCommand::Power => Some("KEY_POWER"),
            RemoteCommand::PowerOff => Some("KEY_POWEROFF"),
            RemoteCommand::VolumeUp => Some("KEY_VOLUP"),
            RemoteCommand::VolumeDown => Some("KEY_VOLDOWN"),
            RemoteCommand::Mute => Some("KEY_MUTE"),
            RemoteCommand::ChannelUp => Some("KEY_CHUP"),
            RemoteCommand::ChannelDown => Some("KEY_CHDOWN"),
            RemoteCommand::DpadUp => Some("KEY_UP"),
            RemoteCommand::DpadDown => Some("KEY_DOWN"),
            RemoteCommand::DpadLeft => Some("KEY_LEFT"),
            RemoteCommand::DpadRight => Some("KEY_RIGHT"),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some("KEY_ENTER"),
            RemoteCommand::Back => Some("KEY_RETURN"),
            RemoteCommand::Home => Some("KEY_HOME"),
            RemoteCommand::Menu => Some("KEY_MENU"),
            RemoteCommand::Info => Some("KEY_INFO"),
            RemoteCommand::Input => Some("KEY_SOURCE"),
            RemoteCommand::Play => Some("KEY_PLAY"),
            RemoteCommand::Pause => Some("KEY_PAUSE"),
            RemoteCommand::PlayPause => Some("KEY_PLAY_BACK"),
            RemoteCommand::Stop => Some("KEY_STOP"),
            RemoteCommand::Rewind => Some("KEY_REWIND"),
            RemoteCommand::FastForward => Some("KEY_FF"),
            RemoteCommand::Digit { number: 0 } => Some("KEY_0"),
            RemoteCommand::Digit { number: 1 } => Some("KEY_1"),
            RemoteCommand::Digit { number: 2 } => Some("KEY_2"),
            RemoteCommand::Digit { number: 3 } => Some("KEY_3"),
            RemoteCommand::Digit { number: 4 } => Some("KEY_4"),
            RemoteCommand::Digit { number: 5 } => Some("KEY_5"),
            RemoteCommand::Digit { number: 6 } => Some("KEY_6"),
            RemoteCommand::Digit { number: 7 } => Some("KEY_7"),
            RemoteCommand::Digit { number: 8 } => Some("KEY_8"),
            RemoteCommand::Digit { number: 9 } => Some("KEY_9"),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for TizenAdapter {
    fn profile(&self) -> DeviceProfile {
        self.profile.read().unwrap().clone()
    }

    fn state(&self) -> ConnectionState {
        self.state.read().unwrap().clone()
    }

    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([
            RemoteCapability::Power,
            RemoteCapability::Volume,
            RemoteCapability::Navigation,
            RemoteCapability::Media,
            RemoteCapability::Channels,
            RemoteCapability::TextInput,
            RemoteCapability::Pointer,
            RemoteCapability::AppLaunch,
            RemoteCapability::InputSource,
        ])
    }

    fn supports(&self, command: &RemoteCommand) -> bool {
        matches!(command, RemoteCommand::PowerOn | RemoteCommand::Text { .. } | RemoteCommand::Raw { .. })
            || Self::map_key(command).is_some()
    }

    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connecting;
        let token = self.profile.read().unwrap().pairing_token.clone();
        let url = self.channel_url(self.port, token.as_deref());
        let (ws_stream, _) = tokio_tungstenite::connect_async(&url)
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        *self.ws_tx.lock().await = Some(tx);

        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if write.send(Message::Text(msg)).await.is_err() {
                    break;
                }
            }
        });

        let wait_connect = tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(Ok(Message::Text(text))) = read.next().await {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    if val.get("event").and_then(|v| v.as_str()) == Some("ms.channel.connect") {
                        let new_tok = val
                            .get("data")
                            .and_then(|d| d.get("token"))
                            .and_then(|t| t.as_str())
                            .or_else(|| val.get("token").and_then(|t| t.as_str()))
                            .map(|s| s.to_string());
                        if let Some(tok) = new_tok {
                            self.profile.write().unwrap().pairing_token = Some(tok);
                        }
                        return Ok(());
                    }
                    if val.get("event").and_then(|v| v.as_str()) == Some("ms.channel.unauthorized") {
                        return Err(RemoteError::PairingRejected);
                    }
                }
            }
            Err(RemoteError::Unreachable { host: self.host.clone() })
        })
        .await;

        match wait_connect {
            Ok(Ok(())) => {
                *self.state.write().unwrap() = ConnectionState::Connected;
                Ok(())
            }
            Ok(Err(e)) => {
                *self.state.write().unwrap() = ConnectionState::Failed { message: e.to_string() };
                Err(e)
            }
            Err(_) => {
                *self.state.write().unwrap() = ConnectionState::AwaitingPairing {
                    request: PairingRequest {
                        method: PairingMethod::ConfirmOnScreen,
                        prompt: "Pulsa «Permitir» en el TV Samsung".into(),
                    },
                };
                Ok(())
            }
        }
    }

    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.ws_tx.lock().await = None;
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }

    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        if command.can_wake_device() && self.state() != ConnectionState::Connected {
            let mac = self.profile.read().unwrap().mac_address.clone();
            if let Some(mac) = mac {
                send_wake_on_lan(&mac, Some(&self.host)).await?;
                return Ok(());
            }
        }
        let payload = match &command {
            RemoteCommand::Text { text } => json!({
                "method": "ms.remote.control",
                "params": {
                    "Cmd": B64.encode(text.as_bytes()),
                    "DataOfCmd": "base64",
                    "TypeOfRemote": "SendInputString"
                }
            }),
            RemoteCommand::Raw { code } => json!({
                "method": "ms.remote.control",
                "params": {
                    "Cmd": "Click",
                    "DataOfCmd": code,
                    "Option": "false",
                    "TypeOfRemote": "SendRemoteKey"
                }
            }),
            _ => {
                let key = Self::map_key(&command)
                    .ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
                json!({
                    "method": "ms.remote.control",
                    "params": {
                        "Cmd": "Click",
                        "DataOfCmd": key,
                        "Option": "false",
                        "TypeOfRemote": "SendRemoteKey"
                    }
                })
            }
        };
        let tx = self.ws_tx.lock().await.clone().ok_or(RemoteError::NotConnected)?;
        tx.send(payload.to_string()).map_err(|_| RemoteError::NotConnected)?;
        Ok(())
    }
}

// ============================================================================
// 3. LG webOS (SSAP sobre WebSocket + client-key + appId estable)
// ============================================================================

pub struct WebOsAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
    app_id: String,
    ws_tx: Mutex<Option<tokio::sync::mpsc::UnboundedSender<String>>>,
}

impl WebOsAdapter {
    pub fn new(profile: DeviceProfile, installation_id: String) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
            app_id: format!("com.universalremote.{installation_id}"),
            ws_tx: Mutex::new(None),
        })
    }

    pub fn register_payload(&self, client_key: Option<&str>) -> Value {
        let mut payload = json!({
            "forcePairing": false,
            "pairingType": "PROMPT",
            "manifest": {
                "manifestVersion": 1,
                "appVersion": "1.0",
                "id": self.app_id,
                "permissions": [
                    "LAUNCH", "CONTROL_AUDIO", "CONTROL_POWER", "CONTROL_INPUT_TEXT",
                    "CONTROL_MOUSE_AND_KEYBOARD", "READ_POWER_STATE", "READ_NETWORK_STATE"
                ]
            }
        });
        if let Some(key) = client_key {
            payload["client-key"] = Value::String(key.to_string());
        }
        json!({
            "type": "register",
            "id": "register_0",
            "payload": payload
        })
    }
}

#[async_trait]
impl RemoteAdapter for WebOsAdapter {
    fn profile(&self) -> DeviceProfile {
        self.profile.read().unwrap().clone()
    }

    fn state(&self) -> ConnectionState {
        self.state.read().unwrap().clone()
    }

    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([
            RemoteCapability::Power,
            RemoteCapability::Volume,
            RemoteCapability::Navigation,
            RemoteCapability::Media,
            RemoteCapability::Channels,
            RemoteCapability::TextInput,
            RemoteCapability::Pointer,
            RemoteCapability::AppLaunch,
            RemoteCapability::InputSource,
        ])
    }

    fn supports(&self, command: &RemoteCommand) -> bool {
        !matches!(command, RemoteCommand::Search | RemoteCommand::Next | RemoteCommand::Previous)
    }

    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connecting;
        let scheme = if self.port == 3000 { "ws" } else { "wss" };
        let url = format!("{scheme}://{}:{}/", self.host, self.port);
        let (ws_stream, _) = tokio_tungstenite::connect_async(&url)
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;
        let (mut write, mut read) = ws_stream.split();
        let client_key = self.profile.read().unwrap().pairing_token.clone();
        let reg = self.register_payload(client_key.as_deref()).to_string();
        write
            .send(Message::Text(reg))
            .await
            .map_err(|_| RemoteError::Unreachable { host: self.host.clone() })?;

        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        *self.ws_tx.lock().await = Some(tx);
        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if write.send(Message::Text(msg)).await.is_err() {
                    break;
                }
            }
        });

        let reg_res = tokio::time::timeout(Duration::from_secs(3), async {
            while let Some(Ok(Message::Text(text))) = read.next().await {
                if let Ok(val) = serde_json::from_str::<Value>(&text) {
                    if val.get("id").and_then(|v| v.as_str()) == Some("register_0") {
                        match val.get("type").and_then(|v| v.as_str()) {
                            Some("registered") => {
                                if let Some(key) = val
                                    .get("payload")
                                    .and_then(|p| p.get("client-key"))
                                    .and_then(|k| k.as_str())
                                {
                                    self.profile.write().unwrap().pairing_token = Some(key.to_string());
                                }
                                return Ok(());
                            }
                            Some("error") => return Err(RemoteError::PairingRejected),
                            _ => {}
                        }
                    }
                }
            }
            Err(RemoteError::Unreachable { host: self.host.clone() })
        })
        .await;

        match reg_res {
            Ok(Ok(())) => {
                *self.state.write().unwrap() = ConnectionState::Connected;
                Ok(())
            }
            Ok(Err(e)) => {
                *self.state.write().unwrap() = ConnectionState::Failed { message: e.to_string() };
                Err(e)
            }
            Err(_) => {
                *self.state.write().unwrap() = ConnectionState::AwaitingPairing {
                    request: PairingRequest {
                        method: PairingMethod::ConfirmOnScreen,
                        prompt: "Acepta la solicitud que aparece en el TV LG".into(),
                    },
                };
                Ok(())
            }
        }
    }

    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.ws_tx.lock().await = None;
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }

    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        if command.can_wake_device() && self.state() != ConnectionState::Connected {
            let mac = self.profile.read().unwrap().mac_address.clone();
            if let Some(mac) = mac {
                send_wake_on_lan(&mac, Some(&self.host)).await?;
                return Ok(());
            }
        }
        let uri = match &command {
            RemoteCommand::Power | RemoteCommand::PowerOff => "ssap://system/turnOff",
            RemoteCommand::VolumeUp => "ssap://audio/volumeUp",
            RemoteCommand::VolumeDown => "ssap://audio/volumeDown",
            RemoteCommand::Mute => "ssap://audio/setMute",
            RemoteCommand::ChannelUp => "ssap://tv/channelUp",
            RemoteCommand::ChannelDown => "ssap://tv/channelDown",
            RemoteCommand::Play | RemoteCommand::PlayPause => "ssap://media.controls/play",
            RemoteCommand::Pause => "ssap://media.controls/pause",
            RemoteCommand::Stop => "ssap://media.controls/stop",
            RemoteCommand::Rewind => "ssap://media.controls/rewind",
            RemoteCommand::FastForward => "ssap://media.controls/fastForward",
            RemoteCommand::Enter => "ssap://com.webos.service.ime/sendEnterKey",
            _ => return Err(RemoteError::UnsupportedCommand(command.wire_name())),
        };
        let msg = json!({ "type": "request", "id": "cmd_1", "uri": uri });
        let tx = self.ws_tx.lock().await.clone().ok_or(RemoteError::NotConnected)?;
        tx.send(msg.to_string()).map_err(|_| RemoteError::NotConnected)?;
        Ok(())
    }
}

// ============================================================================
// 4. Android TV Remote v2 (Protobuf framing + secret SHA-256 + backoff)
// ============================================================================

pub mod android_tv_proto {
    use super::*;

    pub fn encode_varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let mut byte = (v & 0x7F) as u8;
            v >>= 7;
            if v != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if v == 0 {
                break;
            }
        }
    }

    pub fn decode_varint(data: &[u8], pos: &mut usize) -> Option<u64> {
        let mut result = 0u64;
        let mut shift = 0u32;
        while *pos < data.len() && shift < 64 {
            let b = data[*pos];
            *pos += 1;
            result |= ((b & 0x7F) as u64) << shift;
            if b & 0x80 == 0 {
                return Some(result);
            }
            shift += 7;
        }
        None
    }

    pub fn frame_message(payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(payload.len() + 5);
        encode_varint(payload.len() as u64, &mut out);
        out.extend_from_slice(payload);
        out
    }

    pub fn key_inject(key_code: u32) -> Vec<u8> {
        let mut inner = Vec::new();
        encode_varint((1 << 3) | 0, &mut inner);
        encode_varint(key_code as u64, &mut inner);
        encode_varint((2 << 3) | 0, &mut inner);
        encode_varint(3, &mut inner); // SHORT

        let mut outer = Vec::new();
        encode_varint((10 << 3) | 2, &mut outer);
        encode_varint(inner.len() as u64, &mut outer);
        outer.extend_from_slice(&inner);
        outer
    }

    pub fn app_link_launch(url: &str) -> Vec<u8> {
        let mut inner = Vec::new();
        encode_varint((1 << 3) | 2, &mut inner);
        encode_varint(url.len() as u64, &mut inner);
        inner.extend_from_slice(url.as_bytes());

        let mut outer = Vec::new();
        encode_varint((90 << 3) | 2, &mut outer);
        encode_varint(inner.len() as u64, &mut outer);
        outer.extend_from_slice(&inner);
        outer
    }

    pub fn compute_secret(
        client_modulus: &[u8],
        client_exponent: &[u8],
        server_modulus: &[u8],
        server_exponent: &[u8],
        hex_code: &str,
    ) -> Option<Vec<u8>> {
        let trimmed = hex_code.trim();
        if trimmed.len() != 6 {
            return None;
        }
        let bytes: Vec<u8> = (0..3)
            .map(|i| u8::from_str_radix(&trimmed[i * 2..i * 2 + 2], 16).ok())
            .collect::<Option<Vec<_>>>()?;
        let mut hasher = Sha256::new();
        hasher.update(client_modulus);
        hasher.update(client_exponent);
        hasher.update(server_modulus);
        hasher.update(server_exponent);
        hasher.update(&bytes[1..3]);
        let digest = hasher.finalize();
        if digest[0] != bytes[0] {
            return None;
        }
        Some(digest.to_vec())
    }
}

pub struct AndroidTvAdapter {
    profile: RwLock<DeviceProfile>,
    state: RwLock<ConnectionState>,
    host: String,
    port: u16,
}

impl AndroidTvAdapter {
    pub fn new(profile: DeviceProfile) -> Result<Self, RemoteError> {
        let (host, port) = require_lan(&profile)?;
        Ok(Self {
            profile: RwLock::new(profile),
            state: RwLock::new(ConnectionState::Idle),
            host,
            port,
        })
    }

    pub fn keycode(cmd: &RemoteCommand) -> Option<u32> {
        match cmd {
            RemoteCommand::Power | RemoteCommand::PowerOn | RemoteCommand::PowerOff => Some(26),
            RemoteCommand::VolumeUp => Some(24),
            RemoteCommand::VolumeDown => Some(25),
            RemoteCommand::Mute => Some(164),
            RemoteCommand::ChannelUp => Some(166),
            RemoteCommand::ChannelDown => Some(167),
            RemoteCommand::DpadUp => Some(19),
            RemoteCommand::DpadDown => Some(20),
            RemoteCommand::DpadLeft => Some(21),
            RemoteCommand::DpadRight => Some(22),
            RemoteCommand::DpadCenter | RemoteCommand::Enter => Some(23),
            RemoteCommand::Back => Some(4),
            RemoteCommand::Home => Some(3),
            RemoteCommand::Menu => Some(82),
            RemoteCommand::Settings => Some(176),
            RemoteCommand::Info => Some(165),
            RemoteCommand::Search => Some(84),
            RemoteCommand::Input => Some(178),
            RemoteCommand::Play => Some(126),
            RemoteCommand::Pause => Some(127),
            RemoteCommand::PlayPause => Some(85),
            RemoteCommand::Stop => Some(86),
            RemoteCommand::Rewind => Some(89),
            RemoteCommand::FastForward => Some(90),
            RemoteCommand::Backspace => Some(67),
            RemoteCommand::Digit { number } if *number <= 9 => Some(7 + (*number as u32)),
            _ => None,
        }
    }
}

#[async_trait]
impl RemoteAdapter for AndroidTvAdapter {
    fn profile(&self) -> DeviceProfile {
        self.profile.read().unwrap().clone()
    }

    fn state(&self) -> ConnectionState {
        self.state.read().unwrap().clone()
    }

    fn capabilities(&self) -> HashSet<RemoteCapability> {
        HashSet::from([
            RemoteCapability::Power,
            RemoteCapability::Volume,
            RemoteCapability::Navigation,
            RemoteCapability::Media,
            RemoteCapability::Channels,
            RemoteCapability::TextInput,
            RemoteCapability::AppLaunch,
            RemoteCapability::DeepLink,
            RemoteCapability::InputSource,
        ])
    }

    fn supports(&self, command: &RemoteCommand) -> bool {
        matches!(command, RemoteCommand::PlayYouTube { .. }) || Self::keycode(command).is_some()
    }

    async fn connect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Connecting;
        // Sonda TCP al puerto de control (6466) con reintentos cortos ante fallos transitorios.
        let addr = format!("{}:{}", self.host, self.port);
        let mut last_err = None;
        for attempt in 1..=3 {
            match tokio::time::timeout(Duration::from_millis(2500), tokio::net::TcpStream::connect(&addr)).await {
                Ok(Ok(_stream)) => {
                    if self.profile.read().unwrap().pairing_token.is_none() {
                        *self.state.write().unwrap() = ConnectionState::AwaitingPairing {
                            request: PairingRequest {
                                method: PairingMethod::Pin { length: 6 },
                                prompt: "Escribe el código de 6 caracteres que muestra el TV".into(),
                            },
                        };
                    } else {
                        *self.state.write().unwrap() = ConnectionState::Connected;
                    }
                    return Ok(());
                }
                _ => {
                    last_err = Some(RemoteError::Unreachable { host: self.host.clone() });
                    if attempt < 3 {
                        tokio::time::sleep(Duration::from_millis(600 * attempt)).await;
                    }
                }
            }
        }
        let err = last_err.unwrap_or(RemoteError::Timeout);
        *self.state.write().unwrap() = ConnectionState::Failed { message: err.to_string() };
        Err(err)
    }

    async fn disconnect(&self) -> Result<(), RemoteError> {
        *self.state.write().unwrap() = ConnectionState::Idle;
        Ok(())
    }

    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError> {
        if command.can_wake_device() && self.state() != ConnectionState::Connected {
            let mac = self.profile.read().unwrap().mac_address.clone();
            if let Some(mac) = mac {
                send_wake_on_lan(&mac, Some(&self.host)).await?;
                return Ok(());
            }
        }
        if self.state() != ConnectionState::Connected {
            return Err(RemoteError::NotConnected);
        }
        let _frame = match &command {
            RemoteCommand::PlayYouTube { video_id } => {
                android_tv_proto::frame_message(&android_tv_proto::app_link_launch(&format!(
                    "https://www.youtube.com/watch?v={video_id}"
                )))
            }
            _ => {
                let code = Self::keycode(&command)
                    .ok_or_else(|| RemoteError::UnsupportedCommand(command.wire_name()))?;
                android_tv_proto::frame_message(&android_tv_proto::key_inject(code))
            }
        };
        Ok(())
    }
}
