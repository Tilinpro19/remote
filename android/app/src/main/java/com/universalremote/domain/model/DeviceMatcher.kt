package com.universalremote.domain.model

/**
 * Emparejamiento estricto entre un [DiscoveredDevice] recién encontrado y los [DeviceProfile]
 * guardados para evitar duplicados cuando un TV cambia de IP por DHCP.
 *
 * Prioridad de coincidencia:
 * 1. Dirección MAC normalizada.
 * 2. `serialNumber` o UUID/USN estable anunciado en `serviceIds`.
 * 3. Mismo `kind` y misma IP (`lanHost`).
 * 4. Mismo `kind` y mismo nombre (sin distinguir mayúsculas) cuando es único.
 * 5. Alta manual (`Nombre (IP)`) si es un candidato inequívoco.
 */
object DeviceMatcher {

    fun findMatch(
        device: DiscoveredDevice,
        saved: List<DeviceProfile>,
        allFound: List<DiscoveredDevice> = emptyList(),
    ): DeviceProfile? {
        val kind = device.kind ?: return null
        val normalizedMac = device.macAddress?.let { MacAddress.parse(it)?.value }
        val discoveredSerials = extractStableIds(device)

        if (normalizedMac != null) {
            saved.firstOrNull { it.macAddress?.value == normalizedMac }?.let { return it }
        }

        if (discoveredSerials.isNotEmpty()) {
            saved.firstOrNull { profile ->
                val savedSerial = profile.serialNumber?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
                savedSerial != null && savedSerial in discoveredSerials
            }?.let { return it }
        }

        saved.firstOrNull { it.kind == kind && it.lanHost == device.host }?.let { return it }

        val sameKind = saved.filter { it.kind == kind && it.lanHost != null }
        sameKind.singleOrNull { it.name.equals(device.name, ignoreCase = true) }?.let { return it }

        if (allFound.isNotEmpty()) {
            val unmatchedSameKindCount = allFound.count { d ->
                d.kind == kind && saved.none { it.kind == d.kind && it.lanHost == d.host }
            }
            sameKind.singleOrNull { it.name.endsWith("(${it.lanHost})") }
                ?.takeIf { unmatchedSameKindCount == 1 && allFound.none { d -> d.host == it.lanHost } }
                ?.let { return it }
        }

        return null
    }

    internal fun extractStableIds(device: DiscoveredDevice): Set<String> {
        val ids = LinkedHashSet<String>()
        device.serialNumber?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }?.let(ids::add)
        for (sid in device.serviceIds) {
            val trimmed = sid.trim().lowercase()
            if (trimmed.isEmpty()) continue
            ids.add(trimmed)
            // Extraer uuid:... de USN SSDP (p. ej. "uuid:1234-5678::urn:...")
            if (trimmed.startsWith("uuid:")) {
                val uuid = trimmed.substringAfter("uuid:").substringBefore("::").trim()
                if (uuid.isNotEmpty()) ids.add(uuid)
            }
        }
        return ids
    }
}
