import SwiftUI

extension Color {
    private static func pair(_ light: UInt32, _ dark: UInt32) -> Color {
        func rgb(_ c: UInt32) -> UIColor {
            UIColor(red: Double(c >> 16 & 0xFF) / 255, green: Double(c >> 8 & 0xFF) / 255, blue: Double(c & 0xFF) / 255, alpha: 1)
        }
        let (light, dark) = (rgb(light), rgb(dark))
        return Color(uiColor: UIColor { $0.userInterfaceStyle == .dark ? dark : light })
    }

    /// What needs a look from the person.
    static let attention = pair(0x9A5B00, 0xE9B156)
    static let danger = pair(0xB3261E, 0xF2877E)
    /// On the accent colour.
    static let onAccent = pair(0xFFFFFF, 0x0B1F19)
    static let fill = Color(uiColor: .secondarySystemBackground)
    static let line = Color(uiColor: .separator)
}

extension ShapeStyle where Self == Color {
    static var attention: Color { .attention }
    static var danger: Color { .danger }
    static var onAccent: Color { .onAccent }
}

nonisolated enum Metrics {
    /// From the edge of the screen to the text, everywhere.
    static let margin: CGFloat = 20
    /// Round glass buttons and the fields beside them.
    static let control: CGFloat = 52
}

struct Hairline: View {
    @Environment(\.displayScale) private var scale

    var body: some View {
        Color.line.frame(height: 1 / scale).accessibilityHidden(true)
    }
}

extension View {
    /// A sheet that is paper, not glass: its controls are glass already, and what lies beneath would shine through the text.
    func calmSheet(_ heights: Set<PresentationDetent>) -> some View {
        presentationDetents(heights).presentationBackground(Color(uiColor: .systemBackground))
    }
}

/// Nothing flies or bounces for people who do not want that.
private struct CalmMotion: ViewModifier {
    @Environment(\.accessibilityReduceMotion) private var isCalm

    func body(content: Content) -> some View {
        content.transaction { if isCalm { $0.animation = nil } }
    }
}

extension View {
    func calmMotion() -> some View { modifier(CalmMotion()) }
}
