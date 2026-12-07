package com.universalremote.core.rust

import android.content.Context
import com.universalremote.core.security.ClientInstallationId
import com.universalremote.core.security.SecretVault
import com.universalremote.domain.model.DeviceProfile
import com.universalremote.domain.model.DeviceTransport
import com.universalremote.hardware.haptics.HapticFeedbackManager
import com.universalremote.hardware.ir.IrHardwareManager
import dagger.hilt.android.qualifiers.ApplicationContext
import java.io.File
import javax.inject.Inject
import javax.inject.Singleton

/**
 * Puente Strangler Fig entre Android y el núcleo multiplataforma en Rust (`remote-core` / UniFFI).
 *
 * Detecta en tiempo de ejecución si la librería nativa `libremote_ffi.so` está presente en el APK;
 * cuando está disponible expone los callbacks nativos (IR, Háptica y Bóveda Keystore) y la
 * migración automática de `remote.db` hacia SQLite de Rust. Si aún no se ha compilado para la ABI
 * actual, degrada de forma segura al flujo Kotlin existente sin romper la app.
 */
@Singleton
class RustCoreBridge @Inject constructor(
    @ApplicationContext private val context: Context,
    private val installationId: ClientInstallationId,
    private val secretVault: SecretVault,
    private val irHardware: IrHardwareManager,
    private val haptics: HapticFeedbackManager,
) {
    val isNativeLibraryAvailable: Boolean by lazy {
        runCatching {
            System.loadLibrary(NATIVE_LIB_NAME)
            true
        }.getOrDefault(false)
    }

    val coreDatabasePath: String
        get() = File(context.filesDir, "remote_core.db").absolutePath

    val roomDatabasePath: String
        get() = context.getDatabasePath("remote.db").absolutePath

    fun buildTelemetry(
        activeDevice: DeviceProfile?,
        connectionLabel: String,
        pingLatencyMs: Int? = null,
        lastWolResult: String? = null,
    ): CoreTelemetry {
        val lan = activeDevice?.transport as? DeviceTransport.Lan
        val pairingStatus = when {
            activeDevice == null -> "Sin dispositivo activo"
            activeDevice.pairingToken != null -> "Emparejado (token cifrado)"
            else -> "Sin emparejar"
        }
        return CoreTelemetry(
            engineBackend = if (isNativeLibraryAvailable) "Rust (remote-core UniFFI)" else "Kotlin + Rust-ready Vault",
            installationId = installationId.id,
            host = lan?.host,
            port = lan?.port,
            pingLatencyMs = pingLatencyMs,
            tofuFingerprint = activeDevice?.pinnedCertificateSha256,
            lastWolResult = lastWolResult,
            pairingStatus = pairingStatus,
            connectionLabel = connectionLabel,
            hasIrEmitter = irHardware.hasIrEmitter(),
        )
    }

    fun encryptSecret(plain: String): String = secretVault.encryptString(plain)

    fun decryptSecret(stored: String): String = secretVault.decryptString(stored)

    fun triggerHapticClick(heavy: Boolean) {
        if (heavy) haptics.performError() else haptics.perform(com.universalremote.domain.model.HapticWeight.LIGHT)
    }

    private companion object {
        const val NATIVE_LIB_NAME = "remote_ffi"
    }
}

data class CoreTelemetry(
    val engineBackend: String,
    val installationId: String,
    val host: String?,
    val port: Int?,
    val pingLatencyMs: Int?,
    val tofuFingerprint: String?,
    val lastWolResult: String?,
    val pairingStatus: String,
    val connectionLabel: String,
    val hasIrEmitter: Boolean,
)
