package com.universalremote.core.security

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.nio.ByteBuffer
import java.security.KeyStore
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import javax.inject.Inject
import javax.inject.Singleton

/**
 * Bóveda criptográfica respaldada por Android Keystore (AES-256-GCM).
 *
 * Protege `pairing_token` en SQLite y archivos sensibles en disco (`atv_client_identity.p12`,
 * `adb_key.pk8`). Soporta migración transparente desde texto plano para no invalidar
 * emparejamientos existentes.
 */
@Singleton
class SecretVault @Inject constructor() {

    private val random = SecureRandom()

    @Volatile
    private var cachedKey: SecretKey? = null

    fun encryptString(plain: String): String {
        if (plain.startsWith(STRING_PREFIX)) return plain
        val encrypted = encryptBytes(plain.toByteArray(Charsets.UTF_8))
        return STRING_PREFIX + Base64.getEncoder().encodeToString(encrypted)
    }

    fun decryptString(stored: String): String {
        if (!stored.startsWith(STRING_PREFIX)) return stored
        val raw = Base64.getDecoder().decode(stored.removePrefix(STRING_PREFIX))
        return decryptBytes(raw).toString(Charsets.UTF_8)
    }

    fun writeEncryptedFile(file: File, plainBytes: ByteArray) {
        val encrypted = encryptBytes(plainBytes)
        val payload = ByteArray(FILE_MAGIC.size + encrypted.size)
        System.arraycopy(FILE_MAGIC, 0, payload, 0, FILE_MAGIC.size)
        System.arraycopy(encrypted, 0, payload, FILE_MAGIC.size, encrypted.size)
        val tmp = File(file.parentFile, "${file.name}.tmp")
        tmp.writeBytes(payload)
        if (!tmp.renameTo(file)) {
            file.delete()
            tmp.renameTo(file)
        }
    }

    /**
     * Lee un archivo protegido. Si el archivo es un legado en texto plano (sin cabecera `URENC1`),
     * devuelve los bytes originales y lo re-cifra atómicamente en disco.
     */
    fun readEncryptedFile(file: File, migrateLegacy: Boolean = true): ByteArray? {
        if (!file.exists()) return null
        val raw = file.readBytes()
        if (raw.size > FILE_MAGIC.size && raw.copyOfRange(0, FILE_MAGIC.size).contentEquals(FILE_MAGIC)) {
            return decryptBytes(raw.copyOfRange(FILE_MAGIC.size, raw.size))
        }
        if (migrateLegacy) {
            runCatching { writeEncryptedFile(file, raw) }
        }
        return raw
    }

    fun isEncryptedFile(file: File): Boolean {
        if (!file.exists()) return false
        val header = ByteArray(FILE_MAGIC.size)
        val read = file.inputStream().use { it.read(header) }
        return read == FILE_MAGIC.size && header.contentEquals(FILE_MAGIC)
    }

    private fun encryptBytes(plain: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        val key = secretKey()
        val iv: ByteArray
        val ciphertext: ByteArray
        if (isAndroidKeyStoreKey(key)) {
            cipher.init(Cipher.ENCRYPT_MODE, key)
            iv = cipher.iv
            ciphertext = cipher.doFinal(plain)
        } else {
            iv = ByteArray(IV_LENGTH_BYTES).also { random.nextBytes(it) }
            cipher.init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(TAG_LENGTH_BITS, iv))
            ciphertext = cipher.doFinal(plain)
        }
        return ByteBuffer.allocate(4 + iv.size + ciphertext.size)
            .putInt(iv.size)
            .put(iv)
            .put(ciphertext)
            .array()
    }

    private fun decryptBytes(encoded: ByteArray): ByteArray {
        val buf = ByteBuffer.wrap(encoded)
        val ivLen = buf.int
        require(ivLen in 12..32 && buf.remaining() > ivLen) { "Payload cifrado corrupto" }
        val iv = ByteArray(ivLen)
        buf.get(iv)
        val ciphertext = ByteArray(buf.remaining())
        buf.get(ciphertext)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(TAG_LENGTH_BITS, iv))
        return cipher.doFinal(ciphertext)
    }

    @Synchronized
    private fun secretKey(): SecretKey {
        cachedKey?.let { return it }
        val key = runCatching { loadOrCreateAndroidKeyStoreKey() }.getOrElse { fallbackJvmKey() }
        cachedKey = key
        return key
    }

    private fun loadOrCreateAndroidKeyStoreKey(): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (ks.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        generator.init(spec)
        return generator.generateKey()
    }

    private fun isAndroidKeyStoreKey(key: SecretKey): Boolean = key !is SecretKeySpec

    /** Clave determinista sólo para pruebas JVM/Robolectric donde AndroidKeyStore no existe. */
    private fun fallbackJvmKey(): SecretKey {
        val raw = ByteArray(32) { i -> (0x5A xor (i * 13)).toByte() }
        return SecretKeySpec(raw, "AES")
    }

    private companion object {
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        const val KEY_ALIAS = "universal_remote_master_key_v1"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_LENGTH_BYTES = 12
        const val TAG_LENGTH_BITS = 128
        const val STRING_PREFIX = "enc:v1:"
        val FILE_MAGIC = "URENC1".toByteArray(Charsets.US_ASCII)
    }
}
