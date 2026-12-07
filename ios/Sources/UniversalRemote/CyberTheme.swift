#if canImport(SwiftUI)
import SwiftUI

enum CyberTheme {
    static let canvasBase = Color(hex: 0x0B0F17)
    static let surface = Color(hex: 0x0F131C)
    static let surfaceElevation = Color(hex: 0x131B26)
    static let wellRecessed = Color(hex: 0x0D131C)
    static let surfaceHigh = Color(hex: 0x262A33)

    static let onSurface = Color(hex: 0xDFE2EE)
    static let onSurfaceVariant = Color(hex: 0xBAC9CC)
    static let outlineVariant = Color(hex: 0x3B494C)

    static let laserCyan = Color(hex: 0x00E5FF)
    static let violetNeon = Color(hex: 0x8B5CF6)
    static let emeraldGreen = Color(hex: 0x10B981)
    static let powerRed = Color(hex: 0xFF453A)

    static var rimGradient: LinearGradient {
        LinearGradient(
            colors: [
                Color.white.opacity(0.18),
                Color.white.opacity(0.06),
                Color.white.opacity(0.02),
            ],
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )
    }

    static func accentRim(_ accent: Color) -> LinearGradient {
        LinearGradient(
            colors: [
                accent.opacity(0.45),
                accent.opacity(0.14),
                Color.white.opacity(0.03),
            ],
            startPoint: .topLeading,
            endPoint: .bottomTrailing
        )
    }
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        self.init(
            .sRGB,
            red: Double((hex >> 16) & 0xFF) / 255.0,
            green: Double((hex >> 8) & 0xFF) / 255.0,
            blue: Double(hex & 0xFF) / 255.0,
            opacity: alpha
        )
    }
}

struct CyberCardModifier: ViewModifier {
    var cornerRadius: CGFloat = 16
    var accent: Color? = nil

    func body(content: Content) -> some View {
        content
            .background(CyberTheme.surfaceElevation)
            .clipShape(RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(accent.map(CyberTheme.accentRim) ?? CyberTheme.rimGradient, lineWidth: 1)
            )
    }
}

extension View {
    func cyberCard(cornerRadius: CGFloat = 16, accent: Color? = nil) -> some View {
        modifier(CyberCardModifier(cornerRadius: cornerRadius, accent: accent))
    }

    func telemetryMono(size: CGFloat = 11, weight: Font.Weight = .medium) -> some View {
        font(.system(size: size, weight: weight, design: .monospaced))
            .monospacedDigit()
    }
}
#endif
