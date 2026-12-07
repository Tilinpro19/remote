#if canImport(SwiftUI)
import RemoteCore
import SwiftUI

struct RemoteControlView: View {
    @Environment(RemoteControllerManager.self) private var remote
    @State private var useTouchpad = false
    @State private var showDiagnostics = false
    @State private var showProControls = true

    var body: some View {
        ScrollView {
            VStack(spacing: 16) {
                headerBar

                // Fila superior: Power + Modo Sencillo/Pro + Touchpad/D-Pad
                HStack(spacing: 12) {
                    tactileButton(icon: "power", label: "POWER", tint: CyberTheme.powerRed) {
                        remote.send(.power)
                    }
                    tactileButton(icon: "rectangle.portrait.and.arrow.right", label: "INPUT", tint: CyberTheme.laserCyan) {
                        remote.send(.input)
                    }
                    tactileButton(
                        icon: useTouchpad ? "dpad.fill" : "hand.draw.fill",
                        label: useTouchpad ? "D-PAD" : "TOUCH",
                        tint: CyberTheme.violetNeon
                    ) {
                        useTouchpad.toggle()
                    }
                    tactileButton(
                        icon: showProControls ? "slider.horizontal.3" : "sparkles",
                        label: showProControls ? "PRO" : "SIMPLE",
                        tint: CyberTheme.emeraldGreen
                    ) {
                        showProControls.toggle()
                    }
                }

                // Zona central: D-Pad táctil o Touchpad
                if useTouchpad {
                    touchpadSurface
                } else {
                    tactileDpad
                }

                // Navegación primaria
                HStack(spacing: 12) {
                    tactileButton(icon: "arrow.uturn.backward", label: "BACK") { remote.send(.back) }
                    tactileButton(icon: "house.fill", label: "HOME", tint: CyberTheme.laserCyan) { remote.send(.home) }
                    tactileButton(icon: "line.3.horizontal", label: "MENU") { remote.send(.menu) }
                }

                // Rockers de Volumen y Canal + Mute
                HStack(spacing: 14) {
                    rockerColumn(title: "VOL", up: .volumeUp, down: .volumeDown, accent: CyberTheme.laserCyan)
                    VStack(spacing: 12) {
                        tactileButton(icon: "speaker.slash.fill", label: "MUTE", tint: CyberTheme.powerRed) {
                            remote.send(.mute)
                        }
                        tactileButton(icon: "info.circle", label: "INFO") {
                            remote.send(.info)
                        }
                    }
                    rockerColumn(title: "CH", up: .channelUp, down: .channelDown, accent: CyberTheme.violetNeon)
                }

                if showProControls {
                    mediaControlsRow
                    quickAppsRow
                }
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 12)
        }
        .background(CyberTheme.canvasBase.ignoresSafeArea())
        .sheet(isPresented: $showDiagnostics) {
            TelemetryDiagnosticsModal()
        }
    }

    private var headerBar: some View {
        HStack {
            VStack(alignment: .leading, spacing: 3) {
                Text("Universal Remote")
                    .font(.system(size: 16, weight: .bold, design: .rounded))
                    .foregroundStyle(CyberTheme.onSurface)
                Button {
                    showDiagnostics = true
                } label: {
                    HStack(spacing: 6) {
                        Circle()
                            .fill(statusColor)
                            .frame(width: 7, height: 7)
                            .shadow(color: statusColor.opacity(0.6), radius: 6)
                        Text(statusLabel)
                            .telemetryMono(size: 11, weight: .semibold)
                            .foregroundStyle(statusColor)
                    }
                }
                .buttonStyle(.plain)
            }
            Spacer()
            Menu {
                ForEach(remote.profiles) { profile in
                    Button(profile.name) {
                        Task { await remote.activate(profile) }
                    }
                }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "tv")
                        .font(.system(size: 12, weight: .semibold))
                    Text(remote.activeProfile?.name ?? "Elegir TV")
                        .telemetryMono(size: 11, weight: .semibold)
                        .lineLimit(1)
                }
                .foregroundStyle(CyberTheme.laserCyan)
                .padding(.horizontal, 12)
                .padding(.vertical, 7)
                .background(CyberTheme.laserCyan.opacity(0.12))
                .clipShape(Capsule())
                .overlay(Capsule().strokeBorder(CyberTheme.accentRim(CyberTheme.laserCyan), lineWidth: 1))
            }
        }
        .padding(12)
        .cyberCard(cornerRadius: 16)
    }

    private var tactileDpad: some View {
        ZStack {
            Circle()
                .fill(CyberTheme.wellRecessed)
                .frame(width: 224, height: 224)
                .overlay(Circle().strokeBorder(CyberTheme.rimGradient, lineWidth: 1))

            VStack {
                dpadArrow("chevron.up", command: .dpadUp)
                Spacer()
                dpadArrow("chevron.down", command: .dpadDown)
            }
            .frame(height: 196)

            HStack {
                dpadArrow("chevron.left", command: .dpadLeft)
                Spacer()
                dpadArrow("chevron.right", command: .dpadRight)
            }
            .frame(width: 196)

            Button {
                remote.send(.dpadCenter)
            } label: {
                Text("OK")
                    .telemetryMono(size: 15, weight: .bold)
                    .foregroundStyle(CyberTheme.laserCyan)
                    .frame(width: 76, height: 76)
                    .background(CyberTheme.surfaceElevation)
                    .clipShape(Circle())
                    .overlay(Circle().strokeBorder(CyberTheme.accentRim(CyberTheme.laserCyan), lineWidth: 1.5))
                    .shadow(color: CyberTheme.laserCyan.opacity(0.25), radius: 10)
            }
            .buttonStyle(.plain)
        }
        .frame(maxWidth: .infinity)
        .padding(.vertical, 8)
    }

    private func dpadArrow(_ systemName: String, command: RemoteCommand) -> some View {
        Button {
            remote.send(command)
        } label: {
            Image(systemName: systemName)
                .font(.system(size: 20, weight: .bold))
                .foregroundStyle(CyberTheme.onSurface)
                .frame(width: 56, height: 56)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    private var touchpadSurface: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 18, style: .continuous)
                .fill(CyberTheme.wellRecessed)
                .overlay(
                    RoundedRectangle(cornerRadius: 18, style: .continuous)
                        .strokeBorder(CyberTheme.accentRim(CyberTheme.laserCyan), lineWidth: 1)
                )
            Text("DESLIZA PARA MOVER · TOCA PARA SELECCIONAR")
                .telemetryMono(size: 10, weight: .semibold)
                .foregroundStyle(CyberTheme.onSurfaceVariant)
        }
        .frame(height: 220)
        .gesture(
            DragGesture(minimumDistance: 0)
                .onChanged { value in
                    if value.translation == .zero {
                        remote.touchpadBegan(x: value.location.x, y: value.location.y)
                    } else {
                        remote.touchpadMoved(x: value.location.x, y: value.location.y)
                    }
                }
                .onEnded { value in
                    remote.touchpadEnded(x: value.location.x, y: value.location.y)
                }
        )
    }

    private func rockerColumn(title: String, up: RemoteCommand, down: RemoteCommand, accent: Color) -> some View {
        VStack(spacing: 0) {
            Button { remote.send(up) } label: {
                Image(systemName: "plus")
                    .font(.system(size: 18, weight: .bold))
                    .foregroundStyle(CyberTheme.onSurface)
                    .frame(maxWidth: .infinity, minHeight: 52)
            }
            .buttonStyle(.plain)

            Text(title)
                .telemetryMono(size: 10, weight: .bold)
                .foregroundStyle(accent)
                .padding(.vertical, 4)

            Button { remote.send(down) } label: {
                Image(systemName: "minus")
                    .font(.system(size: 18, weight: .bold))
                    .foregroundStyle(CyberTheme.onSurface)
                    .frame(maxWidth: .infinity, minHeight: 52)
            }
            .buttonStyle(.plain)
        }
        .frame(maxWidth: .infinity)
        .cyberCard(cornerRadius: 14, accent: accent)
    }

    private var mediaControlsRow: some View {
        HStack(spacing: 10) {
            tactileButton(icon: "backward.fill", label: "REW") { remote.send(.rewind) }
            tactileButton(icon: "playpause.fill", label: "PLAY", tint: CyberTheme.emeraldGreen) { remote.send(.playPause) }
            tactileButton(icon: "stop.fill", label: "STOP") { remote.send(.stop) }
            tactileButton(icon: "forward.fill", label: "FWD") { remote.send(.fastForward) }
        }
    }

    private var quickAppsRow: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("ACCESO RÁPIDO")
                .telemetryMono(size: 10, weight: .bold)
                .foregroundStyle(CyberTheme.onSurfaceVariant)
            HStack(spacing: 10) {
                appChip("Netflix", color: Color(hex: 0xE50914)) { remote.send(.launchApp(.netflix)) }
                appChip("YouTube", color: Color(hex: 0xFF0000)) { remote.send(.launchApp(.youtube)) }
                appChip("Prime", color: Color(hex: 0x00A8E1)) { remote.send(.launchApp(.primeVideo)) }
                appChip("Disney+", color: Color(hex: 0x2962FF)) { remote.send(.launchApp(.disneyPlus)) }
            }
        }
    }

    private func appChip(_ title: String, color: Color, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .telemetryMono(size: 11, weight: .bold)
                .foregroundStyle(CyberTheme.onSurface)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(color.opacity(0.18))
                .clipShape(RoundedRectangle(cornerRadius: 10, style: .continuous))
                .overlay(
                    RoundedRectangle(cornerRadius: 10, style: .continuous)
                        .strokeBorder(color.opacity(0.45), lineWidth: 1)
                )
        }
        .buttonStyle(.plain)
    }

    private func tactileButton(
        icon: String,
        label: String,
        tint: Color = CyberTheme.onSurface,
        action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            VStack(spacing: 4) {
                Image(systemName: icon)
                    .font(.system(size: 16, weight: .semibold))
                    .foregroundStyle(tint)
                Text(label)
                    .telemetryMono(size: 9, weight: .semibold)
                    .foregroundStyle(CyberTheme.onSurfaceVariant)
            }
            .frame(maxWidth: .infinity, minHeight: 54)
            .cyberCard(cornerRadius: 12)
        }
        .buttonStyle(.plain)
    }

    private var statusColor: Color {
        switch remote.connectionState {
        case .connected: return CyberTheme.emeraldGreen
        case .connecting, .reconnecting, .waking: return CyberTheme.laserCyan
        case .awaitingPairing: return CyberTheme.violetNeon
        default: return CyberTheme.powerRed
        }
    }

    private var statusLabel: String {
        switch remote.connectionState {
        case .connected: return "LAN CONECTADO"
        case .connecting: return "CONECTANDO…"
        case .reconnecting(let n): return "RECONECTANDO #\(n)"
        case .waking: return "WAKE-ON-LAN…"
        case .awaitingPairing: return "ESPERANDO PIN"
        case .failed: return "SIN CONEXIÓN"
        case .idle: return remote.activeProfile == nil ? "SIN TV" : "LISTO"
        }
    }
}
#endif
