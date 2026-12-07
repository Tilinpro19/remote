use crate::domain::RemoteError;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

const VERSION: u32 = 1;
const PBKDF2_ITERATIONS: u32 = 120_000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PortableKeys {
    pub android_tv_pkcs12: Option<Vec<u8>>,
    pub fire_tv_adb_pkcs8: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    v: u32,
    kdf: String,
    iter: u32,
    salt: String,
    iv: String,
    ct: String,
}

#[derive(Serialize, Deserialize)]
struct InnerKeys {
    #[serde(skip_serializing_if = "Option::is_none")]
    atv_p12: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    adb_pk8: Option<String>,
}

/// Exporta claves RSA en el mismo formato cifrado JSON (PBKDF2-HMAC-SHA256 + AES-256-GCM) que
/// `PortableKeyBundle.kt` en Android.
pub fn export_portable_keys(keys: &PortableKeys, passphrase: &str) -> Result<Vec<u8>, RemoteError> {
    if passphrase.is_empty() {
        return Err(RemoteError::Protocol("La contraseña no puede estar vacía".into()));
    }
    let inner = InnerKeys {
        atv_p12: keys.android_tv_pkcs12.as_ref().map(|b| B64.encode(b)),
        adb_pk8: keys.fire_tv_adb_pkcs8.as_ref().map(|b| B64.encode(b)),
    };
    let plain = serde_json::to_vec(&inner).map_err(|e| RemoteError::Protocol(e.to_string()))?;

    let mut salt = [0u8; 16];
    let mut iv = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut iv);

    let mut derived = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, PBKDF2_ITERATIONS, &mut derived);

    let cipher = Aes256Gcm::new_from_slice(&derived)
        .map_err(|e| RemoteError::Protocol(e.to_string()))?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&iv), plain.as_ref())
        .map_err(|e| RemoteError::Protocol(e.to_string()))?;

    let env = Envelope {
        v: VERSION,
        kdf: "PBKDF2WithHmacSHA256".into(),
        iter: PBKDF2_ITERATIONS,
        salt: B64.encode(salt),
        iv: B64.encode(iv),
        ct: B64.encode(ciphertext),
    };
    serde_json::to_vec(&env).map_err(|e| RemoteError::Protocol(e.to_string()))
}

pub fn import_portable_keys(bundle: &[u8], passphrase: &str) -> Result<PortableKeys, RemoteError> {
    if passphrase.is_empty() {
        return Err(RemoteError::Protocol("La contraseña no puede estar vacía".into()));
    }
    let env: Envelope =
        serde_json::from_slice(bundle).map_err(|e| RemoteError::Protocol(e.to_string()))?;
    if env.v != VERSION {
        return Err(RemoteError::Protocol(format!("Versión no soportada: {}", env.v)));
    }
    let salt = B64.decode(&env.salt).map_err(|e| RemoteError::Protocol(e.to_string()))?;
    let iv = B64.decode(&env.iv).map_err(|e| RemoteError::Protocol(e.to_string()))?;
    let ct = B64.decode(&env.ct).map_err(|e| RemoteError::Protocol(e.to_string()))?;
    if iv.len() != 12 {
        return Err(RemoteError::Protocol("IV inválido".into()));
    }

    let mut derived = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, env.iter.max(10_000), &mut derived);

    let cipher = Aes256Gcm::new_from_slice(&derived)
        .map_err(|e| RemoteError::Protocol(e.to_string()))?;
    let plain = cipher
        .decrypt(Nonce::from_slice(&iv), ct.as_ref())
        .map_err(|_| RemoteError::InvalidCode("Contraseña incorrecta o backup corrupto".into()))?;

    let inner: InnerKeys =
        serde_json::from_slice(&plain).map_err(|e| RemoteError::Protocol(e.to_string()))?;

    Ok(PortableKeys {
        android_tv_pkcs12: match inner.atv_p12 {
            Some(s) => Some(B64.decode(s).map_err(|e| RemoteError::Protocol(e.to_string()))?),
            None => None,
        },
        fire_tv_adb_pkcs8: match inner.adb_pk8 {
            Some(s) => Some(B64.decode(s).map_err(|e| RemoteError::Protocol(e.to_string()))?),
            None => None,
        },
    })
}
