use crate::domain::{
    DeviceKind, DeviceProfile, DeviceTransport, Favorite, MacAddress, Macro, MacroStep, RemoteError,
    SecureStorage,
};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Almacenamiento SQLite unificado en Rust (`devices`, `macros`, `favorites`, `ir_codesets`,
/// `ir_codes`). Es compatible a nivel de esquema con la base Room de Android (`remote.db`) y
/// permite importar/migrar automáticamente perfiles existentes.
pub struct RemoteStore {
    conn: Mutex<Connection>,
    secure: Option<Arc<dyn SecureStorage>>,
}

impl RemoteStore {
    pub fn open(path: impl AsRef<Path>, secure: Option<Arc<dyn SecureStorage>>) -> Result<Self, RemoteError> {
        let conn = Connection::open(path).map_err(|e| RemoteError::Storage(e.to_string()))?;
        let store = Self {
            conn: Mutex::new(conn),
            secure,
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory(secure: Option<Arc<dyn SecureStorage>>) -> Result<Self, RemoteError> {
        let conn = Connection::open_in_memory().map_err(|e| RemoteError::Storage(e.to_string()))?;
        let store = Self {
            conn: Mutex::new(conn),
            secure,
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> Result<(), RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS devices (
                 id TEXT PRIMARY KEY NOT NULL,
                 name TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 transport_type TEXT NOT NULL,
                 host TEXT,
                 port INTEGER,
                 ir_codeset_id INTEGER,
                 ir_bridge_url TEXT,
                 bt_address TEXT,
                 mac_address TEXT,
                 model TEXT,
                 serial_number TEXT,
                 pairing_token TEXT,
                 cert_sha256 TEXT,
                 last_connected_at INTEGER,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS macros (
                 id TEXT PRIMARY KEY NOT NULL,
                 device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 steps_json TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS favorites (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 device_id TEXT NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
                 label TEXT NOT NULL,
                 type TEXT NOT NULL,
                 payload TEXT NOT NULL,
                 position INTEGER NOT NULL,
                 UNIQUE(device_id, type, payload)
             );
             CREATE TABLE IF NOT EXISTS ir_codesets (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 brand TEXT NOT NULL,
                 category TEXT NOT NULL,
                 label TEXT NOT NULL,
                 popularity INTEGER NOT NULL,
                 source_key TEXT NOT NULL UNIQUE
             );
             CREATE TABLE IF NOT EXISTS ir_codes (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 codeset_id INTEGER NOT NULL REFERENCES ir_codesets(id) ON DELETE CASCADE,
                 function_name TEXT NOT NULL,
                 protocol TEXT NOT NULL,
                 device INTEGER NOT NULL,
                 subdevice INTEGER NOT NULL,
                 function INTEGER NOT NULL,
                 pronto TEXT,
                 UNIQUE(codeset_id, function_name)
             );",
        )
        .map_err(|e| RemoteError::Storage(e.to_string()))
    }

    pub fn upsert_device(&self, profile: &DeviceProfile) -> Result<(), RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let existing_created: Option<i64> = conn
            .query_row("SELECT created_at FROM devices WHERE id = ?1", params![&profile.id], |r| r.get(0))
            .optional()
            .map_err(|e| RemoteError::Storage(e.to_string()))?;
        let created_at = existing_created.unwrap_or(now);

        let (transport_type, host, port, ir_codeset_id, ir_bridge_url, bt_address) = match &profile.transport {
            DeviceTransport::Lan { host, port } => ("LAN", Some(host.as_str()), Some(*port as i64), None, None, None),
            DeviceTransport::Infrared { codeset_id, bridge_url } => {
                ("IR", None, None, Some(*codeset_id), bridge_url.as_deref(), None)
            }
            DeviceTransport::Bluetooth { address } => ("BT", None, None, None, None, Some(address.as_str())),
        };

        let stored_token = match (&profile.pairing_token, &self.secure) {
            (Some(tok), Some(sec)) => Some(sec.encrypt(tok.clone())?),
            (Some(tok), None) => Some(tok.clone()),
            (None, _) => None,
        };

        conn.execute(
            "INSERT OR REPLACE INTO devices (
                id, name, kind, transport_type, host, port, ir_codeset_id, ir_bridge_url,
                bt_address, mac_address, model, serial_number, pairing_token, cert_sha256,
                last_connected_at, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                profile.id,
                profile.name,
                profile.kind.as_db_str(),
                transport_type,
                host,
                port,
                ir_codeset_id,
                ir_bridge_url,
                bt_address,
                profile.mac_address.as_ref().map(|m| m.as_str()),
                profile.model,
                profile.serial_number,
                stored_token,
                profile.pinned_certificate_sha256,
                profile.last_connected_at,
                created_at,
            ],
        )
        .map_err(|e| RemoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_devices(&self) -> Result<Vec<DeviceProfile>, RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, kind, transport_type, host, port, ir_codeset_id, ir_bridge_url,
                        bt_address, mac_address, model, serial_number, pairing_token, cert_sha256,
                        last_connected_at
                 FROM devices ORDER BY COALESCE(last_connected_at, 0) DESC, created_at DESC",
            )
            .map_err(|e| RemoteError::Storage(e.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<i64>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<String>>(11)?,
                    row.get::<_, Option<String>>(12)?,
                    row.get::<_, Option<String>>(13)?,
                    row.get::<_, Option<i64>>(14)?,
                ))
            })
            .map_err(|e| RemoteError::Storage(e.to_string()))?;

        let mut out = Vec::new();
        for row in rows {
            let (
                id,
                name,
                kind_str,
                transport_type,
                host,
                port,
                ir_codeset_id,
                ir_bridge_url,
                bt_address,
                mac_address,
                model,
                serial_number,
                pairing_token,
                cert_sha256,
                last_connected_at,
            ) = row.map_err(|e| RemoteError::Storage(e.to_string()))?;

            let Some(kind) = DeviceKind::from_db_str(&kind_str) else {
                continue;
            };
            let transport = match transport_type.as_str() {
                "LAN" => {
                    let Some(h) = host else { continue };
                    let p = port
                        .and_then(|v| u16::try_from(v).ok())
                        .or_else(|| kind.default_control_port());
                    let Some(p) = p else { continue };
                    DeviceTransport::Lan { host: h, port: p }
                }
                "IR" => {
                    let Some(cid) = ir_codeset_id else { continue };
                    DeviceTransport::Infrared {
                        codeset_id: cid,
                        bridge_url: ir_bridge_url,
                    }
                }
                "BT" => {
                    let Some(addr) = bt_address else { continue };
                    DeviceTransport::Bluetooth { address: addr }
                }
                _ => continue,
            };

            let decrypted_token = match (pairing_token, &self.secure) {
                (Some(tok), Some(sec)) => Some(sec.decrypt(tok.clone()).unwrap_or(tok)),
                (tok, _) => tok,
            };

            out.push(DeviceProfile {
                id,
                name,
                kind,
                transport,
                mac_address: mac_address.as_deref().and_then(MacAddress::parse),
                model,
                serial_number,
                pairing_token: decrypted_token,
                pinned_certificate_sha256: cert_sha256,
                last_connected_at,
            });
        }
        Ok(out)
    }

    pub fn get_device(&self, id: &str) -> Result<Option<DeviceProfile>, RemoteError> {
        Ok(self.list_devices()?.into_iter().find(|d| d.id == id))
    }

    pub fn delete_device(&self, id: &str) -> Result<(), RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        conn.execute("DELETE FROM devices WHERE id = ?1", params![id])
            .map_err(|e| RemoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn save_macro(&self, m: &Macro) -> Result<(), RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        let steps_json = serde_json::to_string(&m.steps).map_err(|e| RemoteError::Storage(e.to_string()))?;
        conn.execute(
            "INSERT OR REPLACE INTO macros (id, device_id, name, steps_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![m.id, m.device_id, m.name, steps_json, m.created_at],
        )
        .map_err(|e| RemoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_macros(&self, device_id: &str) -> Result<Vec<Macro>, RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT id, device_id, name, steps_json, created_at FROM macros WHERE device_id = ?1 ORDER BY created_at ASC")
            .map_err(|e| RemoteError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![device_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })
            .map_err(|e| RemoteError::Storage(e.to_string()))?;

        let mut out = Vec::new();
        for row in rows {
            let (id, dev_id, name, steps_json, created_at) =
                row.map_err(|e| RemoteError::Storage(e.to_string()))?;
            let steps: Vec<MacroStep> = serde_json::from_str(&steps_json).unwrap_or_default();
            out.push(Macro {
                id,
                device_id: dev_id,
                name,
                steps,
                created_at,
            });
        }
        Ok(out)
    }

    pub fn add_favorite(&self, device_id: &str, label: &str, kind: &str, payload: &str) -> Result<(), RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        let next_pos: i32 = conn
            .query_row(
                "SELECT COALESCE(MAX(position) + 1, 0) FROM favorites WHERE device_id = ?1",
                params![device_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        conn.execute(
            "INSERT OR IGNORE INTO favorites (device_id, label, type, payload, position)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![device_id, label, kind, payload, next_pos],
        )
        .map_err(|e| RemoteError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn list_favorites(&self, device_id: &str) -> Result<Vec<Favorite>, RemoteError> {
        let conn = self.conn.lock().map_err(|e| RemoteError::Storage(e.to_string()))?;
        let mut stmt = conn
            .prepare("SELECT id, device_id, label, type, payload, position FROM favorites WHERE device_id = ?1 ORDER BY position ASC")
            .map_err(|e| RemoteError::Storage(e.to_string()))?;
        let rows = stmt
            .query_map(params![device_id], |r| {
                Ok(Favorite {
                    id: r.get(0)?,
                    device_id: r.get(1)?,
                    label: r.get(2)?,
                    kind: r.get(3)?,
                    payload: r.get(4)?,
                    position: r.get(5)?,
                })
            })
            .map_err(|e| RemoteError::Storage(e.to_string()))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| RemoteError::Storage(e.to_string()))
    }

    /// Migra automáticamente todos los dispositivos desde una base Room existente (`remote.db`)
    /// preservando tokens, huellas TLS y direcciones MAC.
    pub fn migrate_from_room_db(&self, room_db_path: impl AsRef<Path>) -> Result<usize, RemoteError> {
        let source = RemoteStore::open(room_db_path, self.secure.clone())?;
        let devices = source.list_devices()?;
        let mut migrated = 0usize;
        for dev in devices {
            self.upsert_device(&dev)?;
            migrated += 1;
        }
        Ok(migrated)
    }
}
