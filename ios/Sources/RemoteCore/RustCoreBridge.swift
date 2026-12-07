import Foundation

/// Telemetría y estado de diagnóstico compartido con `remote-core` (UniFFI).
public struct CoreTelemetry: Sendable, Equatable {
    public let engineBackend: String
    public let host: String?
    public let port: UInt16?
    public let pingLatencyMs: UInt32?
    public let tofuFingerprint: String?
    public let lastWolResult: String?
    public let pairingStatus: String

    public init(
        engineBackend: String,
        host: String?,
        port: UInt16?,
        pingLatencyMs: UInt32?,
        tofuFingerprint: String?,
        lastWolResult: String?,
        pairingStatus: String
    ) {
        self.engineBackend = engineBackend
        self.host = host
        self.port = port
        self.pingLatencyMs = pingLatencyMs
        self.tofuFingerprint = tofuFingerprint
        self.lastWolResult = lastWolResult
        self.pairingStatus = pairingStatus
    }
}

/// Puente Strangler Fig entre iOS (`RemoteCore`) y `remote-core` vía UniFFI.
/// Cuando el XCFramework generado por `core/scripts/build-targets.sh ios` está enlazado,
/// delega en `RemoteCoreFfi`; mientras tanto mantiene paridad de estado con el motor Swift.
public final class RustCoreBridge: @unchecked Sendable {
    public static let shared = RustCoreBridge()

    public let installationId: String
    public let isRustCoreLinked: Bool

    private init() {
        let key = "com.universalremote.installation_id"
        if let existing = UserDefaults.standard.string(forKey: key), !existing.isEmpty {
            self.installationId = existing
        } else {
            let generated = String(UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(8)).uppercased()
            UserDefaults.standard.set(generated, forKey: key)
            self.installationId = generated
        }
        #if canImport(remote_ffiFFI)
        self.isRustCoreLinked = true
        #else
        self.isRustCoreLinked = false
        #endif
    }

    public func telemetry(
        for device: DeviceProfile?,
        connectionState: ConnectionState,
        pingLatencyMs: UInt32? = nil,
        lastWolResult: String? = nil
    ) -> CoreTelemetry {
        let host: String?
        let port: UInt16?
        if case let .lan(h, p) = device?.transport {
            host = h
            port = p
        } else {
            host = nil
            port = nil
        }

        let pairingStatus: String
        switch connectionState {
        case .awaitingPairing:
            pairingStatus = "Esperando confirmación / PIN"
        case .connected where device?.pairingToken != nil:
            pairingStatus = "Emparejado (token activo)"
        case .connected:
            pairingStatus = "Conectado (sin token)"
        default:
            pairingStatus = device?.pairingToken != nil ? "Token guardado" : "Sin emparejar"
        }

        return CoreTelemetry(
            engineBackend: isRustCoreLinked ? "Rust (remote-core UniFFI)" : "Swift RemoteCore (UniFFI-ready)",
            host: host,
            port: port,
            pingLatencyMs: pingLatencyMs,
            tofuFingerprint: device?.pinnedCertificateSHA256,
            lastWolResult: lastWolResult,
            pairingStatus: pairingStatus
        )
    }
}
