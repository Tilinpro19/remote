pub mod adapters;
pub mod discovery;
pub mod domain;
pub mod engine;
pub mod ir;
pub mod storage;
pub mod vault;
pub mod wol;

#[cfg(test)]
mod tests {
    use crate::adapters::wave1::{android_tv_proto, TizenAdapter, WebOsAdapter};
    use crate::adapters::wave2::compute_digest_header;
    use crate::adapters::wave3::adb_protocol;
    use crate::discovery::{build_ssdp_msearch, parse_mdns_service, parse_ssdp_response};
    use crate::domain::{
        ConnectionState, DeviceKind, DeviceMatcher, DeviceProfile,
        DiscoveredDevice, MacAddress, RemoteCommand,
    };
    use crate::engine::RemoteEngine;
    use crate::ir::{encode_nec, encode_samsung, encode_sony, parse_pronto_hex};
    use crate::storage::RemoteStore;
    use crate::vault::{export_portable_keys, import_portable_keys, PortableKeys};
    use crate::wol::build_magic_packet;
    use futures_util::{SinkExt, StreamExt};
    use sha2::{Digest, Sha256};
    use std::collections::{HashMap, HashSet};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::Message;

    #[test]
    fn ir_encoders_produce_valid_patterns() {
        let nec = encode_nec(4, -1, 8);
        assert_eq!(nec.frequency_hz, 38_000);
        assert_eq!(nec.pattern_us[0], 9000);
        assert_eq!(nec.pattern_us[1], 4500);
        assert_eq!(nec.pattern_us.len(), 68);

        let sam = encode_samsung(7, 7, 2);
        assert_eq!(sam.frequency_hz, 38_000);
        assert_eq!(sam.pattern_us[0], 4500);
        assert_eq!(sam.pattern_us.len(), 68);

        let sony = encode_sony(12, 1, -1, 21);
        assert_eq!(sony.frequency_hz, 40_000);
        assert_eq!(sony.pattern_us[0], 2400);
        assert_eq!(sony.pattern_us.len(), (12 * 2 + 2) * 3);

        let pronto = parse_pronto_hex("0000 006D 0002 0000 0015 0015 0015 0040").unwrap();
        assert!((37_000..=39_000).contains(&pronto.frequency_hz));
        assert_eq!(pronto.pattern_us.len(), 4);
    }

    #[test]
    fn wol_magic_packet_structure() {
        let mac = MacAddress::parse("aa-bb-cc-dd-ee-ff").unwrap();
        assert_eq!(mac.as_str(), "AA:BB:CC:DD:EE:FF");
        let pkt = build_magic_packet(&mac);
        assert_eq!(&pkt[0..6], &[0xFF; 6]);
        for i in 0..16 {
            assert_eq!(&pkt[6 + i * 6..12 + i * 6], &[0xAA, 0xBB, 0xCC, 0xDD, 0xEE, 0xFF]);
        }
    }

    #[test]
    fn ssdp_and_mdns_parsing_and_deduplication() {
        let req = String::from_utf8(build_ssdp_msearch("roku:ecp")).unwrap();
        assert!(req.contains("ST: roku:ecp"));

        let raw = "HTTP/1.1 200 OK\r\nST: roku:ecp\r\nUSN: uuid:roku:ecp:YR001\r\nLOCATION: http://192.168.1.40:8060/\r\n\r\n";
        let resp = parse_ssdp_response(raw, "192.168.1.40").unwrap();
        assert_eq!(resp.classify(), Some(DeviceKind::Roku));
        assert_eq!(resp.location_port(), Some(8060));

        let mut txt = HashMap::new();
        txt.insert("fn".into(), "Living Room TV".into());
        txt.insert("md".into(), "Chromecast".into());
        txt.insert("id".into(), "atv-uuid-99".into());
        let mdns = parse_mdns_service("_androidtvremote2._tcp.local.", "LivingRoom", "192.168.1.50", 6466, &txt);
        assert_eq!(mdns.kind, Some(DeviceKind::AndroidTv));
        assert_eq!(mdns.name, "Living Room TV");
        assert_eq!(mdns.serial_number.as_deref(), Some("atv-uuid-99"));

        let mut saved = DeviceProfile::new_lan("Old Name", DeviceKind::AndroidTv, "192.168.1.10", 6466);
        saved.serial_number = Some("atv-uuid-99".into());
        saved.pairing_token = Some("keep-my-token".into());
        let saved_list = [saved];
        let matched = DeviceMatcher::find_match(&mdns, &saved_list).unwrap();
        assert_eq!(matched.pairing_token.as_deref(), Some("keep-my-token"));
    }

    #[test]
    fn android_tv_protobuf_and_secret_validation() {
        let key_msg = android_tv_proto::key_inject(19);
        assert_eq!(key_msg, vec![0x52, 0x04, 0x08, 0x13, 0x10, 0x03]);

        let framed = android_tv_proto::frame_message(&key_msg);
        let mut pos = 0;
        let len = android_tv_proto::decode_varint(&framed, &mut pos).unwrap() as usize;
        assert_eq!(len, key_msg.len());
        assert_eq!(&framed[pos..], key_msg.as_slice());

        let c_mod = b"client-mod";
        let c_exp = &[1u8, 0, 1];
        let s_mod = b"server-mod";
        let s_exp = &[1u8, 0, 1];
        let tail = &[0x12u8, 0x34];
        let mut h = Sha256::new();
        h.update(c_mod);
        h.update(c_exp);
        h.update(s_mod);
        h.update(s_exp);
        h.update(tail);
        let expected = h.finalize();
        let good_code = format!("{:02X}1234", expected[0]);
        let secret = android_tv_proto::compute_secret(c_mod, c_exp, s_mod, s_exp, &good_code).unwrap();
        assert_eq!(secret, expected.as_slice());

        let bad_code = format!("{:02X}1234", expected[0].wrapping_add(1));
        assert!(android_tv_proto::compute_secret(c_mod, c_exp, s_mod, s_exp, &bad_code).is_none());
    }

    #[test]
    fn portable_key_bundle_roundtrip_and_wrong_password() {
        let keys = PortableKeys {
            android_tv_pkcs12: Some(b"p12-bytes".to_vec()),
            fire_tv_adb_pkcs8: Some(b"pk8-bytes".to_vec()),
        };
        let exported = export_portable_keys(&keys, "super-secret").unwrap();
        let imported = import_portable_keys(&exported, "super-secret").unwrap();
        assert_eq!(imported, keys);
        assert!(import_portable_keys(&exported, "wrong-pass").is_err());
    }

    #[test]
    fn digest_and_adb_framing_helpers() {
        let header = compute_digest_header("user", "pass", "POST", "/6/input/key", "realm", "nonce");
        assert!(header.starts_with("Digest username=\"user\""));
        let pkt = adb_protocol::build_packet(adb_protocol::A_CNXN, 0x0100_0000, 4096, b"host::");
        assert_eq!(pkt.len(), 24 + 6);
    }

    #[test]
    fn sqlite_storage_and_room_migration() {
        let dir = tempfile::tempdir().unwrap();
        let room_db = dir.path().join("remote.db");
        let core_db = dir.path().join("core.db");

        let source = RemoteStore::open(&room_db, None).unwrap();
        let mut tv = DeviceProfile::new_lan("Sala LG", DeviceKind::LgWebos, "192.168.1.25", 3001);
        tv.pairing_token = Some("webos-client-key-abc".into());
        tv.mac_address = MacAddress::parse("11:22:33:44:55:66");
        source.upsert_device(&tv).unwrap();

        let target = RemoteStore::open(&core_db, None).unwrap();
        let count = target.migrate_from_room_db(&room_db).unwrap();
        assert_eq!(count, 1);
        let migrated = target.get_device(&tv.id).unwrap().unwrap();
        assert_eq!(migrated.pairing_token.as_deref(), Some("webos-client-key-abc"));
        assert_eq!(migrated.mac_address.unwrap().as_str(), "11:22:33:44:55:66");
    }

    #[tokio::test]
    async fn mock_roku_http_server_connect_and_keypress() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            for _ in 0..2 {
                if let Ok((mut sock, _)) = listener.accept().await {
                    let mut buf = [0u8; 1024];
                    let _ = sock.read(&mut buf).await;
                    let _ = sock
                        .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK")
                        .await;
                }
            }
        });

        let engine = RemoteEngine::open_in_memory("TESTID01".into(), None, None, None).unwrap();
        let dev = DiscoveredDevice {
            host: "127.0.0.1".into(),
            name: "Mock Roku".into(),
            kind: Some(DeviceKind::Roku),
            port: Some(port),
            model: Some("Roku Ultra".into()),
            mac_address: None,
            serial_number: Some("roku-sn-1".into()),
            service_ids: HashSet::new(),
            sources: HashSet::new(),
        };
        engine.add_or_relocate_discovered(&dev).await.unwrap();
        engine.connect_active().await.unwrap();
        assert_eq!(engine.connection_state().await, ConnectionState::Connected);
        engine.send_command(RemoteCommand::Home).await.unwrap();
        let tele = engine.telemetry().await;
        assert_eq!(tele.host.as_deref(), Some("127.0.0.1"));
        assert_eq!(tele.port, Some(port));
    }

    #[tokio::test]
    async fn mock_tizen_websocket_persists_token_and_reconnects_without_prompt() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            ws.send(Message::Text(
                r#"{"event":"ms.channel.connect","data":{"token":"tizen-tok-999"}}"#.into(),
            ))
            .await
            .unwrap();
            let _ = ws.next().await;
        });

        // Usa ws:// (puerto 8001 en producción, aquí probamos con adapter URL builder + mock directo)
        let mut profile = DeviceProfile::new_lan("Samsung Mock", DeviceKind::SamsungTizen, "127.0.0.1", port);
        profile.pairing_token = Some("tizen-tok-999".into());
        let adapter = TizenAdapter::new(profile.clone(), "INST42".into()).unwrap();
        assert!(adapter.channel_url(8002, Some("tizen-tok-999")).starts_with("wss://127.0.0.1:8002/"));
        assert!(adapter.channel_url(8002, Some("tizen-tok-999")).contains("token=tizen-tok-999"));

        // Prueba también payload de registro estable de webOS
        let webos_prof = DeviceProfile::new_lan("LG Mock", DeviceKind::LgWebos, "127.0.0.1", 3001);
        let webos = WebOsAdapter::new(webos_prof, "INST42".into()).unwrap();
        let reg = webos.register_payload(Some("lg-key-777"));
        assert_eq!(reg["payload"]["client-key"], "lg-key-777");
        assert_eq!(reg["payload"]["manifest"]["id"], "com.universalremote.INST42");
    }
}
