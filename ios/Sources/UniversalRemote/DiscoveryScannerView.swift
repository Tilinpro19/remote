#if canImport(SwiftUI)
import RemoteCore
import SwiftUI

struct DiscoveryScannerView: View {
    @Environment(RemoteControllerManager.self) private var remote
    @State private var manualHost = ""
    @State private var manualKind: DeviceKind = .androidTV
    @State private var showManualSheet = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 18) {
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("ESCÁNER HÍBRIDO")
                            .telemetryMono(size: 11, weight: .bold)
                            .foregroundStyle(CyberTheme.laserCyan)
                        Text("Dispositivos LAN (mDNS + SSDP)")
                            .font(.system(size: 20, weight: .bold, design: .rounded))
                            .foregroundStyle(CyberTheme.onSurface)
                    }
                    Spacer()
                    Button {
                        if remote.isDiscovering {
                            remote.stopDiscovery()
                        } else {
                            remote.startDiscovery()
                        }
                    } label: {
                        Text(remote.isDiscovering ? "DETENER" : "ESCANEAR")
                            .telemetryMono(size: 11, weight: .bold)
                            .foregroundStyle(CyberTheme.canvasBase)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .background(remote.isDiscovering ? CyberTheme.powerRed : CyberTheme.laserCyan)
                            .clipShape(Capsule())
                    }
                    .buttonStyle(.plain)
                }

                // Guardados
                if !remote.profiles.isEmpty {
                    VStack(alignment: .leading, spacing: 10) {
                        Text("MIS TELEVISORES")
                            .telemetryMono(size: 10, weight: .bold)
                            .foregroundStyle(CyberTheme.onSurfaceVariant)
                        ForEach(remote.profiles) { profile in
                            HStack {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(profile.name)
                                        .font(.system(size: 15, weight: .semibold))
                                        .foregroundStyle(CyberTheme.onSurface)
                                    Text("\(profile.kind.rawValue.uppercased()) · \(profile.lanHost ?? "Local")")
                                        .telemetryMono(size: 11)
                                        .foregroundStyle(CyberTheme.onSurfaceVariant)
                                }
                                Spacer()
                                if profile.id == remote.activeProfile?.id {
                                    Text("ACTIVO")
                                        .telemetryMono(size: 10, weight: .bold)
                                        .foregroundStyle(CyberTheme.emeraldGreen)
                                        .padding(.horizontal, 8)
                                        .padding(.vertical, 4)
                                        .background(CyberTheme.emeraldGreen.opacity(0.15))
                                        .clipShape(Capsule())
                                }
                            }
                            .padding(14)
                            .cyberCard(cornerRadius: 14, accent: profile.id == remote.activeProfile?.id ? CyberTheme.emeraldGreen : nil)
                            .onTapGesture {
                                Task { await remote.activate(profile) }
                            }
                        }
                    }
                }

                // Descubiertos
                VStack(alignment: .leading, spacing: 10) {
                    HStack {
                        Text("ENCONTRADOS EN RED")
                            .telemetryMono(size: 10, weight: .bold)
                            .foregroundStyle(CyberTheme.onSurfaceVariant)
                        Spacer()
                        Button("+ IP Manual") { showManualSheet = true }
                            .telemetryMono(size: 11, weight: .semibold)
                            .foregroundStyle(CyberTheme.violetNeon)
                    }

                    if remote.discovery.devices.isEmpty {
                        Text(remote.isDiscovering ? "Buscando televisores en tu red Wi-Fi…" : "Pulsa ESCANEAR para descubrir televisores compatibles.")
                            .font(.system(size: 13))
                            .foregroundStyle(CyberTheme.onSurfaceVariant)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .padding(16)
                            .cyberCard(cornerRadius: 14)
                    } else {
                        ForEach(remote.discovery.devices) { device in
                            HStack {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text(device.name)
                                        .font(.system(size: 15, weight: .semibold))
                                        .foregroundStyle(CyberTheme.onSurface)
                                    Text("\(device.kind?.rawValue.uppercased() ?? "DESCONOCIDO") · \(device.knownHost ?? "mDNS")")
                                        .telemetryMono(size: 11)
                                        .foregroundStyle(CyberTheme.laserCyan)
                                }
                                Spacer()
                                Button("VINCULAR") {
                                    Task { await remote.pair(with: device) }
                                }
                                .telemetryMono(size: 10, weight: .bold)
                                .foregroundStyle(CyberTheme.laserCyan)
                                .padding(.horizontal, 12)
                                .padding(.vertical, 6)
                                .background(CyberTheme.laserCyan.opacity(0.14))
                                .clipShape(Capsule())
                            }
                            .padding(14)
                            .cyberCard(cornerRadius: 14)
                        }
                    }
                }
            }
            .padding(16)
        }
        .background(CyberTheme.canvasBase.ignoresSafeArea())
        .sheet(isPresented: $showManualSheet) {
            manualEntrySheet
        }
    }

    private var manualEntrySheet: some View {
        NavigationStack {
            Form {
                TextField("IP del televisor (ej. 192.168.1.50)", text: $manualHost)
                Picker("Protocolo", selection: $manualKind) {
                    Text("Android TV / Google TV").tag(DeviceKind.androidTV)
                    Text("Samsung Tizen").tag(DeviceKind.samsungTizen)
                    Text("LG webOS").tag(DeviceKind.lgWebOS)
                    Text("Roku").tag(DeviceKind.roku)
                }
                Button("Conectar") {
                    let trimmed = manualHost.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard !trimmed.isEmpty else { return }
                    Task {
                        _ = await remote.addManualDevice(name: "\(manualKind.rawValue) (\(trimmed))", kind: manualKind, host: trimmed)
                        showManualSheet = false
                    }
                }
            }
            .navigationTitle("Alta manual por IP")
        }
    }
}
#endif
