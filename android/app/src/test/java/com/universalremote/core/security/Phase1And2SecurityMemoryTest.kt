package com.universalremote.core.security

import com.universalremote.domain.adapter.AdapterEvent
import com.universalremote.domain.adapter.RemoteAdapter
import com.universalremote.domain.manager.RemoteControllerManager
import com.universalremote.domain.model.ConnectionState
import com.universalremote.domain.model.DeviceKind
import com.universalremote.domain.model.DeviceMatcher
import com.universalremote.domain.model.DeviceProfile
import com.universalremote.domain.model.DeviceTransport
import com.universalremote.domain.model.DiscoveredDevice
import com.universalremote.domain.model.MacAddress
import com.universalremote.domain.model.RemoteCapability
import com.universalremote.domain.model.RemoteCommand
import com.universalremote.domain.repository.DeviceRepository
import com.universalremote.domain.repository.SessionPreferences
import java.io.File
import javax.crypto.AEADBadTagException
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.isActive
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.advanceTimeBy
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.runCurrent
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class Phase1And2SecurityMemoryTest {

    @Test
    fun `SecretVault cifra cadenas y migra texto plano legado`() {
        val vault = SecretVault()
        val encrypted = vault.encryptString("super-secret-token")
        assertTrue(encrypted.startsWith("enc:v1:"))
        assertNotEquals("super-secret-token", encrypted)
        assertEquals("super-secret-token", vault.decryptString(encrypted))
        // Legado en texto plano se devuelve intacto sin fallar.
        assertEquals("legacy-plain-token", vault.decryptString("legacy-plain-token"))
    }

    @Test
    fun `SecretVault cifra archivos y migra binarios legados`() {
        val vault = SecretVault()
        val tmp = File.createTempFile("vault_test", ".bin")
        try {
            val plain = byteArrayOf(1, 2, 3, 4, 5, 6, 7, 8)
            tmp.writeBytes(plain)
            assertFalse(vault.isEncryptedFile(tmp))

            // Lectura con migración: devuelve bytes originales y re-cifra el archivo en disco.
            val readFirst = vault.readEncryptedFile(tmp, migrateLegacy = true)
            assertArrayEquals(plain, readFirst)
            assertTrue(vault.isEncryptedFile(tmp))

            val readSecond = vault.readEncryptedFile(tmp)
            assertArrayEquals(plain, readSecond)
        } finally {
            tmp.delete()
        }
    }

    @Test
    fun `PortableKeyBundle exporta e importa claves cifradas con contraseña`() {
        val keys = PortableKeyBundle.Keys(
            androidTvPkcs12 = "mock-pkcs12-content".toByteArray(),
            fireTvAdbPkcs8 = "mock-pkcs8-content".toByteArray(),
        )
        val pass = "clave-segura-2026".toCharArray()
        val exported = PortableKeyBundle.exportEncrypted(keys, pass)
        assertFalse(String(exported).contains("mock-pkcs12-content"))

        val imported = PortableKeyBundle.importEncrypted(exported, "clave-segura-2026".toCharArray())
        assertEquals(keys, imported)

        try {
            PortableKeyBundle.importEncrypted(exported, "clave-incorrecta".toCharArray())
            fail("Debió fallar con contraseña incorrecta")
        } catch (_: AEADBadTagException) {
            // Esperado
        }
    }

    @Test
    fun `DeviceMatcher prioriza MAC y serialNumber sobre IP y nombre`() {
        val saved = listOf(
            DeviceProfile(
                id = "tv-1",
                name = "TV Salón",
                kind = DeviceKind.SAMSUNG_TIZEN,
                transport = DeviceTransport.Lan("192.168.1.10", 8002),
                macAddress = MacAddress.parse("AA:BB:CC:DD:EE:FF"),
                serialNumber = "uuid-salon-1234",
                pairingToken = "tok-123",
                pinnedCertificateSha256 = "sha-abc",
            ),
        )

        // El TV cambió de IP y de nombre visible, pero conserva MAC.
        val byMac = DiscoveredDevice(
            host = "192.168.1.55",
            name = "Samsung (192.168.1.55)",
            kind = DeviceKind.SAMSUNG_TIZEN,
            port = 8002,
            macAddress = "aa-bb-cc-dd-ee-ff",
        )
        assertEquals("tv-1", DeviceMatcher.findMatch(byMac, saved)?.id)

        // El TV cambió de IP y anuncia su UUID en serviceIds (SSDP USN).
        val byUsn = DiscoveredDevice(
            host = "192.168.1.77",
            name = "Otro Nombre",
            kind = DeviceKind.SAMSUNG_TIZEN,
            port = 8002,
            serviceIds = setOf("uuid:uuid-salon-1234::urn:samsung.com:device:RemoteControlReceiver:1"),
        )
        assertEquals("tv-1", DeviceMatcher.findMatch(byUsn, saved)?.id)
    }

    @Test
    fun `RemoteControllerManager respeta el periodo de gracia en segundo plano y preserva tokens al relocalizar`() = runTest(UnconfinedTestDispatcher()) {
        val profile = DeviceProfile(
            id = "atv-1",
            name = "Google TV",
            kind = DeviceKind.ANDROID_TV,
            transport = DeviceTransport.Lan("10.0.0.10", 6466),
            pairingToken = "cert-fp-1",
            pinnedCertificateSha256 = "pinned-sha-1",
        )
        val repo = InMemoryDevices(listOf(profile))
        val adapters = mutableListOf<TrackingAdapter>()
        val manager = RemoteControllerManager(
            adapterFactory = { p -> TrackingAdapter(p).also(adapters::add) },
            deviceRepository = repo,
            preferences = InMemoryPreferences(),
            scope = backgroundScope,
            backgroundGraceMs = 20_000L,
            forTest = Unit,
        )

        manager.onForeground()
        manager.selectDevice("atv-1")
        advanceUntilIdle()
        val adapter = adapters.single()
        assertEquals(
            "connectCalls=${adapter.connectCalls}, disconnectCalls=${adapter.disconnectCalls}, scopeActive=${backgroundScope.isActive}, active=${manager.activeDevice.value?.id}",
            ConnectionState.Connected,
            adapter.state.value,
        )

        // Paso breve a segundo plano (< 20 s): NO desconecta.
        manager.onBackground()
        advanceTimeBy(10_000L)
        runCurrent()
        assertEquals(ConnectionState.Connected, adapter.state.value)
        manager.onForeground()
        advanceTimeBy(25_000L)
        runCurrent()
        assertEquals(ConnectionState.Connected, adapter.state.value)

        // Paso prolongado a segundo plano (> 20 s): desconecta limpiamente.
        manager.onBackground()
        advanceTimeBy(21_000L)
        runCurrent()
        assertEquals(ConnectionState.Idle, adapter.state.value)

        // Relocalización por cambio de IP preserva pairingToken y pinnedCertificateSha256.
        manager.relocate("atv-1", "10.0.0.99", MacAddress.parse("11:22:33:44:55:66"), "sn-99")
        advanceUntilIdle()
        val updated = repo.get("atv-1")!!
        assertEquals("10.0.0.99", updated.lanHost)
        assertEquals("cert-fp-1", updated.pairingToken)
        assertEquals("pinned-sha-1", updated.pinnedCertificateSha256)
        assertEquals("11:22:33:44:55:66", updated.macAddress?.value)
        assertEquals("sn-99", updated.serialNumber)
    }

    private class TrackingAdapter(override val profile: DeviceProfile) : RemoteAdapter {
        var connectCalls = 0
        var disconnectCalls = 0
        override val state = MutableStateFlow<ConnectionState>(ConnectionState.Idle)
        override val events = MutableSharedFlow<AdapterEvent>()
        override val capabilities = setOf(RemoteCapability.POWER)
        override suspend fun connect() {
            connectCalls++
            state.value = ConnectionState.Connected
        }
        override suspend fun disconnect() {
            disconnectCalls++
            state.value = ConnectionState.Idle
        }
        override suspend fun send(command: RemoteCommand) = Unit
    }

    private class InMemoryDevices(initial: List<DeviceProfile>) : DeviceRepository {
        private val devices = MutableStateFlow(initial.associateBy { it.id })
        override fun observeDevices(): Flow<List<DeviceProfile>> = devices.map { it.values.toList() }
        override suspend fun get(id: String) = devices.value[id]
        override suspend fun upsert(profile: DeviceProfile) {
            devices.value += profile.id to profile
        }
        override suspend fun delete(id: String) {
            devices.value -= id
        }
    }

    private class InMemoryPreferences : SessionPreferences {
        override val activeDeviceId = MutableStateFlow<String?>(null)
        override suspend fun setActiveDeviceId(id: String?) { activeDeviceId.value = id }
        override val hapticsEnabled = MutableStateFlow(true)
        override suspend fun setHapticsEnabled(enabled: Boolean) = Unit
        override val volumeKeysEnabled = MutableStateFlow(false)
        override suspend fun setVolumeKeysEnabled(enabled: Boolean) = Unit
        override val autoWakeEnabled = MutableStateFlow(false)
        override suspend fun setAutoWakeEnabled(enabled: Boolean) = Unit
    }
}
