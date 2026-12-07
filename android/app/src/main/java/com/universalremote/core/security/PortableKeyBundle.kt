package com.universalremote.core.security

import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec
import org.json.JSONObject

/**
 * Contenedor cifrado portable (PBKDF2-HMAC-SHA256 + AES-256-GCM) para exportar e importar
 * las claves RSA de Android TV (`atv_client_identity.p12`) y Fire TV (`adb_key.pk8`).
 *
 * El formato JSON es idéntico al soportado por `remote-core` en Rust, permitiendo migrar
 * emparejamientos sin volver a introducir PINs ni aceptar depuración ADB.
 */
object PortableKeyBundle {

    data class Keys(
        val androidTvPkcs12: ByteArray? = null,
        val fireTvAdbPkcs8: ByteArray? = null,
    ) {
        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is Keys) return false
            return androidTvPkcs12.contentEquals(other.androidTvPkcs12) &&
                fireTvAdbPkcs8.contentEquals(other.fireTvAdbPkcs8)
        }

        override fun hashCode(): Int {
            var result = androidTvPkcs12?.contentHashCode() ?: 0
            result = 31 * result + (fireTvAdbPkcs8?.contentHashCode() ?: 0)
            return result
        }
    }

    private const val VERSION = 1
    private const val PBKDF2_ITERATIONS = 120_000
    private const val SALT_BYTES = 16
    private const val IV_BYTES = 12
    private const val KEY_BITS = 256
    private const val TAG_BITS = 128

    fun exportEncrypted(keys: Keys, passphrase: CharArray): ByteArray {
        require(passphrase.isNotEmpty()) { "La contraseña no puede estar vacía" }
        val inner = JSONObject().apply {
            keys.androidTvPkcs12?.let { put("atv_p12", Base64.getEncoder().encodeToString(it)) }
            keys.fireTvAdbPkcs8?.let { put("adb_pk8", Base64.getEncoder().encodeToString(it)) }
        }.toString().toByteArray(Charsets.UTF_8)

        val random = SecureRandom()
        val salt = ByteArray(SALT_BYTES).also { random.nextBytes(it) }
        val iv = ByteArray(IV_BYTES).also { random.nextBytes(it) }
        val key = deriveKey(passphrase, salt, PBKDF2_ITERATIONS)

        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(TAG_BITS, iv))
        val ciphertext = cipher.doFinal(inner)

        val envelope = JSONObject()
            .put("v", VERSION)
            .put("kdf", "PBKDF2WithHmacSHA256")
            .put("iter", PBKDF2_ITERATIONS)
            .put("salt", Base64.getEncoder().encodeToString(salt))
            .put("iv", Base64.getEncoder().encodeToString(iv))
            .put("ct", Base64.getEncoder().encodeToString(ciphertext))
        return envelope.toString().toByteArray(Charsets.UTF_8)
    }

    fun importEncrypted(bundle: ByteArray, passphrase: CharArray): Keys {
        require(passphrase.isNotEmpty()) { "La contraseña no puede estar vacía" }
        val envelope = JSONObject(bundle.toString(Charsets.UTF_8))
        val version = envelope.optInt("v", -1)
        require(version == VERSION) { "Versión de backup de claves no soportada: $version" }
        val iterations = envelope.optInt("iter", PBKDF2_ITERATIONS).coerceAtLeast(10_000)
        val salt = Base64.getDecoder().decode(envelope.getString("salt"))
        val iv = Base64.getDecoder().decode(envelope.getString("iv"))
        val ciphertext = Base64.getDecoder().decode(envelope.getString("ct"))

        val key = deriveKey(passphrase, salt, iterations)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, iv))
        val plain = cipher.doFinal(ciphertext).toString(Charsets.UTF_8)

        val inner = JSONObject(plain)
        val atv = inner.optString("atv_p12").takeIf { it.isNotEmpty() }?.let { Base64.getDecoder().decode(it) }
        val adb = inner.optString("adb_pk8").takeIf { it.isNotEmpty() }?.let { Base64.getDecoder().decode(it) }
        return Keys(androidTvPkcs12 = atv, fireTvAdbPkcs8 = adb)
    }

    private fun deriveKey(passphrase: CharArray, salt: ByteArray, iterations: Int): SecretKeySpec {
        val factory = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256")
        val spec = PBEKeySpec(passphrase, salt, iterations, KEY_BITS)
        return try {
            SecretKeySpec(factory.generateSecret(spec).encoded, "AES")
        } finally {
            spec.clearPassword()
        }
    }
}
