use crate::domain::{MacAddress, RemoteError};
use std::net::{Ipv4Addr, SocketAddrV4};
use tokio::net::UdpSocket;

/// Construye el paquete mágico Wake-on-LAN de 102 bytes: 6x 0xFF seguido de 16x MAC.
pub fn build_magic_packet(mac: &MacAddress) -> [u8; 102] {
    let mut packet = [0u8; 102];
    packet[0..6].fill(0xFF);
    let mac_bytes = mac.bytes();
    for i in 0..16 {
        let offset = 6 + i * 6;
        packet[offset..offset + 6].copy_from_slice(&mac_bytes);
    }
    packet
}

/// Envía el paquete mágico por broadcast global (`255.255.255.255:9`) y opcionalmente por
/// broadcast de subred / unicast al último host conocido.
pub async fn send_wake_on_lan(
    mac: &MacAddress,
    last_known_host: Option<&str>,
) -> Result<(), RemoteError> {
    let packet = build_magic_packet(mac);
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| RemoteError::Protocol(format!("UDP bind WoL: {e}")))?;
    socket
        .set_broadcast(true)
        .map_err(|e| RemoteError::Protocol(format!("UDP broadcast WoL: {e}")))?;

    let mut targets = vec![SocketAddrV4::new(Ipv4Addr::BROADCAST, 9)];
    if let Some(host) = last_known_host {
        if let Ok(ip) = host.parse::<Ipv4Addr>() {
            let octets = ip.octets();
            let subnet_bcast = Ipv4Addr::new(octets[0], octets[1], octets[2], 255);
            targets.push(SocketAddrV4::new(subnet_bcast, 9));
            targets.push(SocketAddrV4::new(ip, 9));
        }
    }

    for target in targets {
        let _ = socket.send_to(&packet, target).await;
    }
    Ok(())
}
