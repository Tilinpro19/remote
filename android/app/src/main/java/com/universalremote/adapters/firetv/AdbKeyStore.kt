package com.universalremote.adapters.firetv

import android.content.Context
import com.universalremote.core.security.SecretVault
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.security.KeyFactory
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.SecureRandom
import java.security.interfaces.RSAPrivateCrtKey
import java.security.spec.PKCS8EncodedKeySpec
import java.security.spec.RSAPublicKeySpec
import javax.inject.Inject
import javax.inject.Singleton

/**
 * Par RSA 2048 con el que el móvil se identifica ante `adbd` (equivalente a `~/.android/adbkey`).
 * Se genera una vez y se guarda en PKCS#8 en `filesDir`, privado de la app, igual que la identidad
 * de Android TV. Si se pierde, el Fire TV vuelve a pedir "¿Permitir depuración?".
 */
@Singleton
class AdbKeyStore @Inject constructor(
    @ApplicationContext private val context: Context,
    private val vault: SecretVault,
) {
    private var cached: KeyPair? = null

    @Synchronized
    fun keyPair(): KeyPair {
        cached?.let { return it }
        val file = File(context.filesDir, FILE_NAME)
        val loaded = runCatching { vault.readEncryptedFile(file)?.let(::readBytes) }.getOrNull() ?: generate(file)
        cached = loaded
        return loaded
    }

    /** Exporta el PKCS#8 en memoria para incluirlo en un [com.universalremote.core.security.PortableKeyBundle]. */
    @Synchronized
    fun exportRawBytes(): ByteArray {
        val pair = keyPair()
        return pair.private.encoded
    }

    /** Importa un PKCS#8 RSA validado y lo persiste cifrado con [SecretVault]. */
    @Synchronized
    fun importRawBytes(pkcs8Bytes: ByteArray) {
        val pair = readBytes(pkcs8Bytes)
        val file = File(context.filesDir, FILE_NAME)
        vault.writeEncryptedFile(file, pkcs8Bytes)
        cached = pair
    }

    private fun readBytes(bytes: ByteArray): KeyPair {
        val factory = KeyFactory.getInstance("RSA")
        val private = factory.generatePrivate(PKCS8EncodedKeySpec(bytes)) as RSAPrivateCrtKey
        val public = factory.generatePublic(RSAPublicKeySpec(private.modulus, private.publicExponent))
        return KeyPair(public, private)
    }

    private fun generate(file: File): KeyPair {
        val pair = KeyPairGenerator.getInstance("RSA").apply { initialize(KEY_BITS, SecureRandom()) }.generateKeyPair()
        vault.writeEncryptedFile(file, pair.private.encoded)
        return pair
    }

    private companion object {
        const val FILE_NAME = "adb_key.pk8"
        const val KEY_BITS = 2048
    }
}
