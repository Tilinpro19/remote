package com.universalremote.core.security

import android.content.Context
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import java.security.SecureRandom
import javax.inject.Inject
import javax.inject.Singleton

/**
 * Identificador persistente por instalación para presentar una identidad estable ante TVs
 * Samsung Tizen y LG webOS, evitando que pidan confirmación "¿Permitir?" tras cambios de IP.
 */
@Singleton
class ClientInstallationId private constructor(
    private val context: Context?,
    private val fixedId: String?,
) {
    @Inject
    constructor(@ApplicationContext context: Context) : this(context, null)

    /** Constructor auxiliar para pruebas unitarias. */
    internal constructor(fixedId: String) : this(null, fixedId)

    @Volatile
    private var cached: String? = fixedId

    val id: String
        get() = cached ?: loadOrCreate()

    val tizenClientName: String
        get() = "UniversalRemote-$id"

    val webOsAppId: String
        get() = "com.universalremote.$id"

    @Synchronized
    private fun loadOrCreate(): String {
        cached?.let { return it }
        val dir = context?.filesDir
        val file = dir?.let { File(it, FILE_NAME) }
        val existing = file?.takeIf { it.exists() }?.runCatching { readText(Charsets.UTF_8).trim() }?.getOrNull()
            ?.takeIf { it.matches(VALID_ID) }
        val resolved = existing ?: generateId().also { generated ->
            file?.let { f ->
                runCatching {
                    val tmp = File(f.parentFile, "$FILE_NAME.tmp")
                    tmp.writeText(generated, Charsets.UTF_8)
                    if (!tmp.renameTo(f)) {
                        f.delete()
                        tmp.renameTo(f)
                    }
                }
            }
        }
        cached = resolved
        return resolved
    }

    private fun generateId(): String {
        val bytes = ByteArray(4)
        SecureRandom().nextBytes(bytes)
        return bytes.joinToString("") { "%02X".format(it) }
    }

    private companion object {
        const val FILE_NAME = "client_installation_id"
        val VALID_ID = Regex("^[0-9A-Fa-f]{8,32}$")
    }
}
