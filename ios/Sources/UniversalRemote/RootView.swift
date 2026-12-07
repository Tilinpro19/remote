#if canImport(SwiftUI)
import RemoteCore
import SwiftUI

/// Punto de montaje principal *Tactile Cyber-Remote* para iOS:
/// Escáner híbrido, Mando Adaptativo/Pro, Protocolos WoL/Telemetría y Validación de emparejamiento.
struct RootView: View {
    @Environment(RemoteControllerManager.self) private var remote
    @State private var selectedTab = 0
    @State private var keyboardText = ""

    var body: some View {
        TabView(selection: $selectedTab) {
            RemoteControlView()
                .tabItem {
                    Label("Mando", systemImage: "av.remote.fill")
                }
                .tag(0)

            DiscoveryScannerView()
                .tabItem {
                    Label("Dispositivos", systemImage: "dot.radiowaves.left.and.right")
                }
                .tag(1)

            ProtocolsAndToolsView()
                .tabItem {
                    Label("Protocolos", systemImage: "waveform.path.ecg")
                }
                .tag(2)
        }
        .tint(CyberTheme.laserCyan)
        .preferredColorScheme(.dark)
        .sheet(isPresented: pairingBinding) {
            if case let .awaitingPairing(request) = remote.connectionState {
                PairingValidationSheet(request: request)
                    .presentationDetents([.medium])
            }
        }
        .alert("Teclado del TV", isPresented: keyboardBinding) {
            TextField("Escribe texto…", text: $keyboardText)
            Button("Enviar") {
                remote.submitText(keyboardText)
                keyboardText = ""
                remote.dismissKeyboard()
            }
            Button("Cancelar", role: .cancel) {
                remote.dismissKeyboard()
            }
        }
    }

    private var pairingBinding: Binding<Bool> {
        Binding(
            get: {
                if case .awaitingPairing = remote.connectionState { return true }
                return false
            },
            set: { _ in }
        )
    }

    private var keyboardBinding: Binding<Bool> {
        Binding(
            get: { remote.keyboardRequest != nil },
            set: { if !$0 { remote.dismissKeyboard() } }
        )
    }
}
#endif
