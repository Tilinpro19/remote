#if canImport(SwiftUI)
import RemoteCore
import SwiftUI

struct ProtocolsAndToolsView: View {
    @Environment(RemoteControllerManager.self) private var remote
    @State private var wolStatus: String?

    var body: some View {
        let tele = RustCoreBridge.shared.telemetry(
            for: remote.activeProfile,
            connectionState: remote.connectionState,
            lastWolResult: wolStatus
        )

        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text("PROTOCOLOS · WOL · TELEMETRÍA")
                    .telemetryMono(size: 11, weight: .bold)
                    .foregroundStyle(CyberTheme.violetNeon)

                // Wake-on-LAN
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("WAKE-ON-LAN")
                            .telemetryMono(size: 11, weight: .bold)
                            .foregroundStyle(CyberTheme.emeraldGreen)
                        Spacer()
                        Text(remote.activeProfile?.macAddress?.description ?? "Sin MAC")
                            .telemetryMono(size: 11)
                            .foregroundStyle(CyberTheme.onSurfaceVariant)
                    }
                    Button {
                        remote.send(.powerOn)
                        wolStatus = "Magic packet enviado"
                    } label: {
                        Text("ENCENDER TV POR RED (WOL)")
                            .telemetryMono(size: 12, weight: .bold)
                            .foregroundStyle(CyberTheme.canvasBase)
                            .frame(maxWidth: .infinity, minHeight: 46)
                            .background(CyberTheme.emeraldGreen)
                            .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                    }
                    .buttonStyle(.plain)
                }
                .padding(16)
                .cyberCard(cornerRadius: 16, accent: CyberTheme.emeraldGreen)

                // Telemetría y Diagnóstico
                VStack(alignment: .leading, spacing: 10) {
                    Text("DIAGNÓSTICO DE SESIÓN")
                        .telemetryMono(size: 11, weight: .bold)
                        .foregroundStyle(CyberTheme.laserCyan)
                    diagnosticRow("MOTOR", tele.engineBackend)
                    diagnosticRow("ENDPOINT", tele.host.map { "\($0):\(tele.port ?? 0)" } ?? "—")
                    diagnosticRow("EMPAREJAMIENTO", tele.pairingStatus)
                    diagnosticRow("HUELLA TOFU", tele.tofuFingerprint.map { String($0.prefix(20)) + "…" } ?? "No fijada")
                    diagnosticRow("ÚLTIMO WOL", tele.lastWolResult ?? "—")

                    HStack(spacing: 10) {
                        Button("RE-EMPAREJAR") {
                            Task { await remote.resetPairing() }
                        }
                        .telemetryMono(size: 11, weight: .bold)
                        .foregroundStyle(CyberTheme.powerRed)
                        .frame(maxWidth: .infinity, minHeight: 42)
                        .background(CyberTheme.powerRed.opacity(0.14))
                        .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                    }
                }
                .padding(16)
                .cyberCard(cornerRadius: 16, accent: CyberTheme.laserCyan)
            }
            .padding(16)
        }
        .background(CyberTheme.canvasBase.ignoresSafeArea())
    }

    private func diagnosticRow(_ label: String, _ value: String) -> some View {
        HStack {
            Text(label)
                .telemetryMono(size: 10, weight: .semibold)
                .foregroundStyle(CyberTheme.onSurfaceVariant)
            Spacer()
            Text(value)
                .telemetryMono(size: 11, weight: .semibold)
                .foregroundStyle(CyberTheme.onSurface)
                .lineLimit(1)
        }
    }
}

struct TelemetryDiagnosticsModal: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            ProtocolsAndToolsView()
                .navigationTitle("Telemetría")
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Cerrar") { dismiss() }
                    }
                }
        }
    }
}

struct PairingValidationSheet: View {
    @Environment(RemoteControllerManager.self) private var remote
    let request: PairingRequest
    @State private var code = ""

    var body: some View {
        VStack(spacing: 18) {
            Text("VALIDACIÓN DE EMPAREJAMIENTO")
                .telemetryMono(size: 12, weight: .bold)
                .foregroundStyle(CyberTheme.violetNeon)
            Text(request.prompt)
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(CyberTheme.onSurface)
                .multilineTextAlignment(.center)

            if case .pin = request.method {
                TextField("Código PIN", text: $code)
                    .telemetryMono(size: 20, weight: .bold)
                    .multilineTextAlignment(.center)
                    .padding(12)
                    .background(CyberTheme.wellRecessed)
                    .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                    .overlay(
                        RoundedRectangle(cornerRadius: 12, style: .continuous)
                            .strokeBorder(CyberTheme.accentRim(CyberTheme.violetNeon), lineWidth: 1)
                    )

                Button("CONFIRMAR CÓDIGO") {
                    Task { await remote.submitPairingCode(code.trimmingCharacters(in: .whitespacesAndNewlines)) }
                }
                .telemetryMono(size: 12, weight: .bold)
                .foregroundStyle(CyberTheme.canvasBase)
                .frame(maxWidth: .infinity, minHeight: 48)
                .background(CyberTheme.violetNeon)
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                .buttonStyle(.plain)
            }
        }
        .padding(24)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background(CyberTheme.surfaceElevation.ignoresSafeArea())
    }
}
#endif
