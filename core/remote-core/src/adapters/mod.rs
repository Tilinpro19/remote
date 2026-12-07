pub mod wave1;
pub mod wave2;
pub mod wave3;

use crate::domain::{
    ConnectionState, DeviceKind, DeviceProfile, IrTransmitter, RemoteCapability, RemoteCommand,
    RemoteError,
};
use async_trait::async_trait;
use std::collections::HashSet;
use std::sync::Arc;

#[async_trait]
pub trait RemoteAdapter: Send + Sync {
    fn profile(&self) -> DeviceProfile;
    fn state(&self) -> ConnectionState;
    fn capabilities(&self) -> HashSet<RemoteCapability>;
    fn supports(&self, command: &RemoteCommand) -> bool;
    async fn connect(&self) -> Result<(), RemoteError>;
    async fn disconnect(&self) -> Result<(), RemoteError>;
    async fn send(&self, command: RemoteCommand) -> Result<(), RemoteError>;
    async fn submit_pairing_code(&self, _code: &str) -> Result<(), RemoteError> {
        Err(RemoteError::UnsupportedCommand("pairing_code".into()))
    }
}

pub fn create_adapter(
    profile: DeviceProfile,
    client_installation_id: String,
    ir_transmitter: Option<Arc<dyn IrTransmitter>>,
) -> Result<Box<dyn RemoteAdapter>, RemoteError> {
    match profile.kind {
        DeviceKind::Roku => Ok(Box::new(wave1::RokuEcpAdapter::new(profile)?)),
        DeviceKind::LgWebos => Ok(Box::new(wave1::WebOsAdapter::new(profile, client_installation_id)?)),
        DeviceKind::SamsungTizen => Ok(Box::new(wave1::TizenAdapter::new(profile, client_installation_id)?)),
        DeviceKind::AndroidTv => Ok(Box::new(wave1::AndroidTvAdapter::new(profile)?)),
        DeviceKind::SonyBravia => Ok(Box::new(wave2::SonyBraviaAdapter::new(profile)?)),
        DeviceKind::Vizio => Ok(Box::new(wave2::VizioAdapter::new(profile)?)),
        DeviceKind::PhilipsJointspace => Ok(Box::new(wave2::PhilipsJointSpaceAdapter::new(profile)?)),
        DeviceKind::Kodi => Ok(Box::new(wave2::KodiAdapter::new(profile)?)),
        DeviceKind::PanasonicViera => Ok(Box::new(wave2::PanasonicVieraAdapter::new(profile)?)),
        DeviceKind::YamahaMusiccast => Ok(Box::new(wave2::YamahaMusicCastAdapter::new(profile)?)),
        DeviceKind::HisenseVidaa => Ok(Box::new(wave3::HisenseVidaaAdapter::new(profile)?)),
        DeviceKind::DenonAvr => Ok(Box::new(wave3::DenonAvrAdapter::new(profile)?)),
        DeviceKind::FireTv => Ok(Box::new(wave3::FireTvAdbAdapter::new(profile)?)),
        DeviceKind::Infrared => Ok(Box::new(wave3::IrRemoteAdapter::new(profile, ir_transmitter)?)),
        DeviceKind::BluetoothHid => Err(RemoteError::UnsupportedDevice("BLUETOOTH_HID requiere capa nativa".into())),
    }
}
