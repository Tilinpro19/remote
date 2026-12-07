use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeviceKind {
    Roku,
    AndroidTv,
    LgWebos,
    SamsungTizen,
    SonyBravia,
    Vizio,
    PhilipsJointspace,
    FireTv,
    HisenseVidaa,
    PanasonicViera,
    YamahaMusiccast,
    DenonAvr,
    Kodi,
    Infrared,
    BluetoothHid,
}

impl DeviceKind {
    pub fn default_control_port(self) -> Option<u16> {
        match self {
            Self::Roku => Some(8060),
            Self::AndroidTv => Some(6466),
            Self::LgWebos => Some(3001),
            Self::SamsungTizen => Some(8002),
            Self::SonyBravia => Some(80),
            Self::Vizio => Some(7345),
            Self::PhilipsJointspace => Some(1926),
            Self::FireTv => Some(5555),
            Self::HisenseVidaa => Some(36669),
            Self::PanasonicViera => Some(55000),
            Self::YamahaMusiccast => Some(80),
            Self::DenonAvr => Some(23),
            Self::Kodi => Some(8080),
            Self::Infrared | Self::BluetoothHid => None,
        }
    }

    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "ROKU" => Some(Self::Roku),
            "ANDROID_TV" => Some(Self::AndroidTv),
            "LG_WEBOS" => Some(Self::LgWebos),
            "SAMSUNG_TIZEN" => Some(Self::SamsungTizen),
            "SONY_BRAVIA" => Some(Self::SonyBravia),
            "VIZIO" => Some(Self::Vizio),
            "PHILIPS_JOINTSPACE" => Some(Self::PhilipsJointspace),
            "FIRE_TV" => Some(Self::FireTv),
            "HISENSE_VIDAA" => Some(Self::HisenseVidaa),
            "PANASONIC_VIERA" => Some(Self::PanasonicViera),
            "YAMAHA_MUSICCAST" => Some(Self::YamahaMusiccast),
            "DENON_AVR" => Some(Self::DenonAvr),
            "KODI" => Some(Self::Kodi),
            "INFRARED" => Some(Self::Infrared),
            "BLUETOOTH_HID" => Some(Self::BluetoothHid),
            _ => None,
        }
    }

    pub fn as_db_str(self) -> &'static str {
        match self {
            Self::Roku => "ROKU",
            Self::AndroidTv => "ANDROID_TV",
            Self::LgWebos => "LG_WEBOS",
            Self::SamsungTizen => "SAMSUNG_TIZEN",
            Self::SonyBravia => "SONY_BRAVIA",
            Self::Vizio => "VIZIO",
            Self::PhilipsJointspace => "PHILIPS_JOINTSPACE",
            Self::FireTv => "FIRE_TV",
            Self::HisenseVidaa => "HISENSE_VIDAA",
            Self::PanasonicViera => "PANASONIC_VIERA",
            Self::YamahaMusiccast => "YAMAHA_MUSICCAST",
            Self::DenonAvr => "DENON_AVR",
            Self::Kodi => "KODI",
            Self::Infrared => "INFRARED",
            Self::BluetoothHid => "BLUETOOTH_HID",
        }
    }

    pub fn precedence(self) -> u8 {
        match self {
            Self::AndroidTv => 2,
            _ => 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DeviceTransport {
    Lan { host: String, port: u16 },
    Infrared { codeset_id: i64, bridge_url: Option<String> },
    Bluetooth { address: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MacAddress(String);

impl MacAddress {
    pub fn parse(raw: &str) -> Option<Self> {
        let hex: String = raw.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() != 12 {
            return None;
        }
        let upper = hex.to_ascii_uppercase();
        let formatted = (0..6)
            .map(|i| &upper[i * 2..i * 2 + 2])
            .collect::<Vec<_>>()
            .join(":");
        Some(Self(formatted))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn bytes(&self) -> [u8; 6] {
        let mut out = [0u8; 6];
        for (i, part) in self.0.split(':').enumerate().take(6) {
            out[i] = u8::from_str_radix(part, 16).unwrap_or(0);
        }
        out
    }
}

impl fmt::Display for MacAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceProfile {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub transport: DeviceTransport,
    pub mac_address: Option<MacAddress>,
    pub model: Option<String>,
    pub serial_number: Option<String>,
    pub pairing_token: Option<String>,
    pub pinned_certificate_sha256: Option<String>,
    pub last_connected_at: Option<i64>,
}

impl DeviceProfile {
    pub fn new_lan(name: impl Into<String>, kind: DeviceKind, host: impl Into<String>, port: u16) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            kind,
            transport: DeviceTransport::Lan { host: host.into(), port },
            mac_address: None,
            model: None,
            serial_number: None,
            pairing_token: None,
            pinned_certificate_sha256: None,
            last_connected_at: None,
        }
    }

    pub fn lan_host(&self) -> Option<&str> {
        match &self.transport {
            DeviceTransport::Lan { host, .. } => Some(host.as_str()),
            _ => None,
        }
    }

    pub fn lan_port(&self) -> Option<u16> {
        match &self.transport {
            DeviceTransport::Lan { port, .. } => Some(*port),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DiscoverySource {
    Ssdp,
    Mdns,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredDevice {
    pub host: String,
    pub name: String,
    pub kind: Option<DeviceKind>,
    pub port: Option<u16>,
    pub model: Option<String>,
    pub mac_address: Option<String>,
    pub serial_number: Option<String>,
    pub service_ids: HashSet<String>,
    pub sources: HashSet<DiscoverySource>,
}

impl DiscoveredDevice {
    pub fn merge_with(&self, other: &Self) -> Self {
        let generic_self = self.name == self.host || self.name.ends_with(&format!("({})", self.host));
        let generic_other = other.name == other.host || other.name.ends_with(&format!("({})", other.host));
        let self_prec = self.kind.map(|k| k.precedence()).unwrap_or(0);
        let other_prec = other.kind.map(|k| k.precedence()).unwrap_or(0);
        let merged_kind = if other_prec > self_prec { other.kind } else { self.kind };
        let merged_port = if merged_kind != self.kind {
            other.port.or(self.port)
        } else {
            self.port.or(other.port)
        };
        let mut service_ids = self.service_ids.clone();
        service_ids.extend(other.service_ids.iter().cloned());
        let mut sources = self.sources.clone();
        sources.extend(other.sources.iter().copied());
        Self {
            host: self.host.clone(),
            name: if generic_self && !generic_other { other.name.clone() } else { self.name.clone() },
            kind: merged_kind,
            port: merged_port,
            model: self.model.clone().or_else(|| other.model.clone()),
            mac_address: self.mac_address.clone().or_else(|| other.mac_address.clone()),
            serial_number: self.serial_number.clone().or_else(|| other.serial_number.clone()),
            service_ids,
            sources,
        }
    }
}

/// Emparejamiento estricto por MAC, serial/UUID, host o nombre para evitar duplicados tras DHCP.
pub struct DeviceMatcher;

impl DeviceMatcher {
    pub fn find_match<'a>(
        device: &DiscoveredDevice,
        saved: &'a [DeviceProfile],
    ) -> Option<&'a DeviceProfile> {
        let kind = device.kind?;
        if let Some(mac) = device.mac_address.as_deref().and_then(MacAddress::parse) {
            if let Some(found) = saved.iter().find(|p| p.mac_address.as_ref() == Some(&mac)) {
                return Some(found);
            }
        }
        let stable_ids = Self::extract_stable_ids(device);
        if !stable_ids.is_empty() {
            if let Some(found) = saved.iter().find(|p| {
                p.serial_number
                    .as_deref()
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty())
                    .map(|s| stable_ids.contains(&s))
                    .unwrap_or(false)
            }) {
                return Some(found);
            }
        }
        if let Some(found) = saved
            .iter()
            .find(|p| p.kind == kind && p.lan_host() == Some(device.host.as_str()))
        {
            return Some(found);
        }
        let same_kind: Vec<&DeviceProfile> = saved
            .iter()
            .filter(|p| p.kind == kind && p.lan_host().is_some())
            .collect();
        let name_matches: Vec<&DeviceProfile> = same_kind
            .iter()
            .copied()
            .filter(|p| p.name.eq_ignore_ascii_case(&device.name))
            .collect();
        if name_matches.len() == 1 {
            return Some(name_matches[0]);
        }
        None
    }

    pub fn extract_stable_ids(device: &DiscoveredDevice) -> HashSet<String> {
        let mut ids = HashSet::new();
        if let Some(sn) = device.serial_number.as_deref().map(|s| s.trim().to_ascii_lowercase()) {
            if !sn.is_empty() {
                ids.insert(sn);
            }
        }
        for sid in &device.service_ids {
            let trimmed = sid.trim().to_ascii_lowercase();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("uuid:") {
                let uuid = rest.split("::").next().unwrap_or("").trim();
                if !uuid.is_empty() {
                    ids.insert(uuid.to_string());
                }
            }
            ids.insert(trimmed);
        }
        ids
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RemoteCapability {
    Power,
    Volume,
    Navigation,
    Media,
    Channels,
    TextInput,
    Pointer,
    AppLaunch,
    DeepLink,
    InputSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyColor {
    Red,
    Green,
    Yellow,
    Blue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StreamingApp {
    Netflix,
    YouTube,
    PrimeVideo,
    DisneyPlus,
    HboMax,
    AppleTv,
    Spotify,
    Plex,
    Twitch,
    Hulu,
    SamsungTvPlus,
    LgChannels,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RemoteCommand {
    Power,
    PowerOn,
    PowerOff,
    VolumeUp,
    VolumeDown,
    Mute,
    ChannelUp,
    ChannelDown,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    DpadCenter,
    Back,
    Home,
    Menu,
    Settings,
    Info,
    Search,
    Input,
    Play,
    Pause,
    PlayPause,
    Stop,
    Rewind,
    FastForward,
    Next,
    Previous,
    Digit { number: u8 },
    ColorKey { color: KeyColor },
    Text { text: String },
    Backspace,
    Enter,
    TouchDelta { dx: f32, dy: f32 },
    Scroll { dx: f32, dy: f32 },
    TouchTap,
    LaunchApp { app: StreamingApp },
    PlayYouTube { video_id: String },
    Raw { code: String },
}

impl RemoteCommand {
    pub fn can_wake_device(&self) -> bool {
        matches!(self, Self::Power | Self::PowerOn)
    }

    pub fn is_continuous(&self) -> bool {
        matches!(self, Self::TouchDelta { .. } | Self::Scroll { .. })
    }

    pub fn wire_name(&self) -> String {
        match self {
            Self::Power => "CMD_POWER".into(),
            Self::PowerOn => "CMD_POWER_ON".into(),
            Self::PowerOff => "CMD_POWER_OFF".into(),
            Self::VolumeUp => "CMD_VOL_UP".into(),
            Self::VolumeDown => "CMD_VOL_DOWN".into(),
            Self::Mute => "CMD_MUTE".into(),
            Self::ChannelUp => "CMD_CH_UP".into(),
            Self::ChannelDown => "CMD_CH_DOWN".into(),
            Self::DpadUp => "CMD_DPAD_UP".into(),
            Self::DpadDown => "CMD_DPAD_DOWN".into(),
            Self::DpadLeft => "CMD_DPAD_LEFT".into(),
            Self::DpadRight => "CMD_DPAD_RIGHT".into(),
            Self::DpadCenter => "CMD_DPAD_CENTER".into(),
            Self::Back => "CMD_BACK".into(),
            Self::Home => "CMD_HOME".into(),
            Self::Menu => "CMD_MENU".into(),
            Self::Settings => "CMD_SETTINGS".into(),
            Self::Info => "CMD_INFO".into(),
            Self::Search => "CMD_SEARCH".into(),
            Self::Input => "CMD_INPUT".into(),
            Self::Play => "CMD_PLAY".into(),
            Self::Pause => "CMD_PAUSE".into(),
            Self::PlayPause => "CMD_PLAY_PAUSE".into(),
            Self::Stop => "CMD_STOP".into(),
            Self::Rewind => "CMD_REWIND".into(),
            Self::FastForward => "CMD_FAST_FORWARD".into(),
            Self::Next => "CMD_NEXT".into(),
            Self::Previous => "CMD_PREVIOUS".into(),
            Self::Digit { number } => format!("CMD_DIGIT_{number}"),
            Self::ColorKey { color } => format!("CMD_COLOR_{:?}", color).to_ascii_uppercase(),
            Self::Text { .. } => "CMD_TEXT".into(),
            Self::Backspace => "CMD_BACKSPACE".into(),
            Self::Enter => "CMD_ENTER".into(),
            Self::TouchDelta { .. } => "CMD_TOUCH_DELTA".into(),
            Self::Scroll { .. } => "CMD_SCROLL".into(),
            Self::TouchTap => "CMD_TOUCH_TAP".into(),
            Self::LaunchApp { app } => format!("CMD_APP_{:?}", app).to_ascii_uppercase(),
            Self::PlayYouTube { .. } => "CMD_PLAY_YOUTUBE".into(),
            Self::Raw { code } => format!("CMD_RAW_{code}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PairingMethod {
    Pin { length: u8 },
    ConfirmOnScreen,
    PreSharedKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairingRequest {
    pub method: PairingMethod,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConnectionState {
    Idle,
    Waking,
    Connecting,
    AwaitingPairing { request: PairingRequest },
    Connected,
    Failed { message: String },
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RemoteError {
    #[error("No hay ningún dispositivo activo")]
    NoActiveDevice,
    #[error("Dispositivo no conectado")]
    NotConnected,
    #[error("No se pudo alcanzar el equipo {host}")]
    Unreachable { host: String },
    #[error("Tiempo de espera agotado")]
    Timeout,
    #[error("Emparejamiento rechazado por el TV")]
    PairingRejected,
    #[error("Código inválido: {0}")]
    InvalidCode(String),
    #[error("Comando no soportado: {0}")]
    UnsupportedCommand(String),
    #[error("Dispositivo no soportado: {0}")]
    UnsupportedDevice(String),
    #[error("Hardware no disponible: {0}")]
    HardwareUnavailable(String),
    #[error("Error de protocolo: {0}")]
    Protocol(String),
    #[error("Error de almacenamiento: {0}")]
    Storage(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroStep {
    pub command: RemoteCommand,
    pub delay_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub steps: Vec<MacroStep>,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Favorite {
    pub id: i64,
    pub device_id: String,
    pub label: String,
    pub kind: String,
    pub payload: String,
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub active_device_id: Option<String>,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub ping_latency_ms: Option<u32>,
    pub tofu_fingerprint: Option<String>,
    pub last_wol_result: Option<String>,
    pub pairing_status: String,
}

/// Callback nativo para transmisión IR (ConsumerIrManager en Android / hub HTTP).
pub trait IrTransmitter: Send + Sync {
    fn has_ir_emitter(&self) -> bool;
    fn transmit(&self, frequency_hz: u32, pattern_us: Vec<u32>) -> Result<(), RemoteError>;
}

/// Callback nativo para retroalimentación háptica.
pub trait HapticFeedback: Send + Sync {
    fn perform_click(&self, heavy: bool);
    fn perform_error(&self);
}

/// Callback nativo para bóveda segura (Android Keystore / iOS Keychain).
pub trait SecureStorage: Send + Sync {
    fn encrypt(&self, plain: String) -> Result<String, RemoteError>;
    fn decrypt(&self, stored: String) -> Result<String, RemoteError>;
}
