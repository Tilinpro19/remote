use crate::domain::{DeviceKind, DiscoveredDevice, DiscoverySource, RemoteError};
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;
use tokio::net::UdpSocket;

pub const SSDP_MULTICAST_ADDR: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
pub const SSDP_PORT: u16 = 1900;

pub const SSDP_SEARCH_TARGETS: &[&str] = &[
    "ssdp:all",
    "roku:ecp",
    "urn:dial-multiscreen-org:service:dial:1",
    "urn:schemas-upnp-org:device:MediaRenderer:1",
    "urn:samsung.com:device:RemoteControlReceiver:1",
    "urn:schemas-sony-com:service:IRCC:1",
    "urn:panasonic-com:service:p00NetworkControl:1",
];

pub const MDNS_SERVICE_TYPES: &[(&str, Option<DeviceKind>)] = &[
    ("_androidtvremote2._tcp.local.", Some(DeviceKind::AndroidTv)),
    ("_googlecast._tcp.local.", None),
    ("_webostv._tcp.local.", Some(DeviceKind::LgWebos)),
    ("_amzn-wplay._tcp.local.", Some(DeviceKind::FireTv)),
    ("_xbmc-jsonrpc-h._tcp.local.", Some(DeviceKind::Kodi)),
    ("_viziocast._tcp.local.", Some(DeviceKind::Vizio)),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsdpResponse {
    pub host: String,
    pub st: String,
    pub usn: Option<String>,
    pub server: Option<String>,
    pub location: Option<String>,
}

impl SsdpResponse {
    pub fn location_port(&self) -> Option<u16> {
        let loc = self.location.as_deref()?;
        let after_scheme = loc.split("://").nth(1)?;
        let authority = after_scheme.split('/').next()?;
        let port_str = authority.rsplit(':').next()?;
        port_str.parse::<u16>().ok()
    }

    pub fn classify(&self) -> Option<DeviceKind> {
        let combined = format!(
            "{} {} {} {}",
            self.st,
            self.usn.as_deref().unwrap_or(""),
            self.server.as_deref().unwrap_or(""),
            self.location.as_deref().unwrap_or("")
        )
        .to_ascii_lowercase();

        if combined.contains("roku:ecp") || combined.contains("roku") {
            Some(DeviceKind::Roku)
        } else if combined.contains("webos") || combined.contains("lge") {
            Some(DeviceKind::LgWebos)
        } else if combined.contains("samsung") || combined.contains("tizen") {
            Some(DeviceKind::SamsungTizen)
        } else if combined.contains("sony") || combined.contains("bravia") || combined.contains("ircc") {
            Some(DeviceKind::SonyBravia)
        } else if combined.contains("panasonic") || combined.contains("viera") {
            Some(DeviceKind::PanasonicViera)
        } else if combined.contains("vizio") || combined.contains("smartcast") {
            Some(DeviceKind::Vizio)
        } else if combined.contains("philips") || combined.contains("jointspace") {
            Some(DeviceKind::PhilipsJointspace)
        } else if combined.contains("yamaha") || combined.contains("musiccast") {
            Some(DeviceKind::YamahaMusiccast)
        } else if combined.contains("denon") || combined.contains("marantz") {
            Some(DeviceKind::DenonAvr)
        } else if combined.contains("kodi") || combined.contains("xbmc") {
            Some(DeviceKind::Kodi)
        } else if combined.contains("hisense") || combined.contains("vidaa") {
            Some(DeviceKind::HisenseVidaa)
        } else if combined.contains("amazon") || combined.contains("firetv") {
            Some(DeviceKind::FireTv)
        } else {
            None
        }
    }
}

pub fn build_ssdp_msearch(search_target: &str) -> Vec<u8> {
    format!(
        "M-SEARCH * HTTP/1.1\r\n\
         HOST: 239.255.255.250:1900\r\n\
         MAN: \"ssdp:discover\"\r\n\
         MX: 2\r\n\
         ST: {search_target}\r\n\r\n"
    )
    .into_bytes()
}

pub fn parse_ssdp_response(raw: &str, host: &str) -> Option<SsdpResponse> {
    let mut lines = raw.lines();
    let first = lines.next()?.trim();
    if !first.starts_with("HTTP/1.1 200") && !first.starts_with("NOTIFY") {
        return None;
    }
    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let st = headers
        .get("st")
        .or_else(|| headers.get("nt"))
        .cloned()
        .unwrap_or_default();
    Some(SsdpResponse {
        host: host.to_string(),
        st,
        usn: headers.get("usn").cloned(),
        server: headers.get("server").cloned(),
        location: headers.get("location").cloned(),
    })
}

/// Parsea registros TXT mDNS (`key=value`) y devuelve un `DiscoveredDevice`.
pub fn parse_mdns_service(
    service_type: &str,
    service_name: &str,
    host: &str,
    port: u16,
    txt: &HashMap<String, String>,
) -> DiscoveredDevice {
    let kind = MDNS_SERVICE_TYPES
        .iter()
        .find(|(st, _)| service_type.contains(st.trim_end_matches(".local.")))
        .and_then(|(_, k)| *k);

    let name = txt
        .get("fn")
        .filter(|s| !s.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| service_name.to_string());

    let mut service_ids = HashSet::new();
    service_ids.insert(format!("{service_type}/{service_name}"));
    if let Some(id) = txt.get("id").filter(|s| !s.trim().is_empty()) {
        service_ids.insert(id.clone());
    }

    let mut sources = HashSet::new();
    sources.insert(DiscoverySource::Mdns);

    DiscoveredDevice {
        host: host.to_string(),
        name,
        kind,
        port: kind.and_then(|k| k.default_control_port()).or((port > 0).then_some(port)),
        model: txt.get("md").cloned(),
        mac_address: txt.get("bt").or_else(|| txt.get("mac")).cloned(),
        serial_number: txt.get("id").or_else(|| txt.get("sn")).cloned(),
        service_ids,
        sources,
    }
}

/// Escaneo SSDP asíncrono sobre Tokio durante `window`.
pub async fn scan_ssdp(window: Duration) -> Result<Vec<DiscoveredDevice>, RemoteError> {
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| RemoteError::Protocol(format!("SSDP bind: {e}")))?;
    let dest = SocketAddrV4::new(SSDP_MULTICAST_ADDR, SSDP_PORT);

    for target in SSDP_SEARCH_TARGETS {
        let req = build_ssdp_msearch(target);
        let _ = socket.send_to(&req, dest).await;
    }

    let mut found: HashMap<String, DiscoveredDevice> = HashMap::new();
    let mut buf = [0u8; 2048];
    let deadline = tokio::time::Instant::now() + window;

    while tokio::time::Instant::now() < deadline {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        match tokio::time::timeout(remaining.min(Duration::from_millis(250)), socket.recv_from(&mut buf)).await {
            Ok(Ok((len, addr))) => {
                let text = String::from_utf8_lossy(&buf[..len]);
                let host = addr.ip().to_string();
                if let Some(resp) = parse_ssdp_response(&text, &host) {
                    if let Some(kind) = resp.classify() {
                        let mut service_ids = HashSet::new();
                        if let Some(usn) = resp.usn.clone() {
                            service_ids.insert(usn);
                        }
                        let mut sources = HashSet::new();
                        sources.insert(DiscoverySource::Ssdp);
                        let port = if kind == DeviceKind::Roku {
                            resp.location_port().or_else(|| kind.default_control_port())
                        } else {
                            kind.default_control_port()
                        };
                        let dev = DiscoveredDevice {
                            host: host.clone(),
                            name: format!("{kind:?} ({host})"),
                            kind: Some(kind),
                            port,
                            model: None,
                            mac_address: None,
                            serial_number: None,
                            service_ids,
                            sources,
                        };
                        found
                            .entry(host)
                            .and_modify(|existing| *existing = existing.merge_with(&dev))
                            .or_insert(dev);
                    }
                }
            }
            _ => continue,
        }
    }

    Ok(found.into_values().collect())
}
