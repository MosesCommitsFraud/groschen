import SwiftUI

extension Color {
    private static func pair(_ light: UInt32, _ dark: UInt32) -> Color {
        func rgb(_ c: UInt32) -> UIColor {
            UIColor(red: Double(c >> 16 & 0xFF) / 255, green: Double(c >> 8 & 0xFF) / 255, blue: Double(c & 0xFF) / 255, alpha: 1)
        }
        let (light, dark) = (rgb(light), rgb(dark))
        return Color(uiColor: UIColor { $0.userInterfaceStyle == .dark ? dark : light })
    }

    // The look in one place. The colours of the icon carry it: dark green and cream, on warm paper.

    /// The page itself.
    static let paper = pair(0xF6F2EA, 0x0D1311)
    /// What lies on the page as a group.
    static let surface = pair(0xFFFFFF, 0x171F1C)
    /// The green of the icon, as a surface. The same in light and dark: what stands on it is cream.
    static let brand = pair(0x1D4B3E, 0x1D4B3E)
    static let cream = pair(0xF4EBDD, 0xF4EBDD)
    /// Cream that is not the main thing on the green.
    static let creamMuted = pair(0xB9C7BC, 0xB9C7BC)
    /// A coin: the round mark in front of a line. Cream on paper, green in the dark, as on the icon.
    static let coin = pair(0xECE2CF, 0x1D4B3E)
    static let onCoin = pair(0x1D4B3E, 0xF4EBDD)
    /// A coin that is not there yet.
    static let coinEmpty = pair(0xDDD6C8, 0x2C3833)
    /// What needs a look from the person.
    static let attention = pair(0x9A5B00, 0xE9B156)
    static let attentionSoft = pair(0xFBEFD5, 0x33290F)
    static let danger = pair(0xB3261E, 0xF2877E)
    /// On the accent colour.
    static let onAccent = pair(0xFFFFFF, 0x0B1F19)
    /// Behind something that can be pressed or typed into.
    static let fill = pair(0xEDE8DE, 0x222B27)
    static let line = pair(0xE2DCD0, 0x27302C)
}

extension ShapeStyle where Self == Color {
    static var attention: Color { .attention }
    static var danger: Color { .danger }
    static var onAccent: Color { .onAccent }
    static var paper: Color { .paper }
    static var surface: Color { .surface }
    static var brand: Color { .brand }
    static var cream: Color { .cream }
    static var creamMuted: Color { .creamMuted }
}

nonisolated enum Metrics {
    /// From the edge of the screen to the text, everywhere.
    static let margin: CGFloat = 20
    /// From the edge of the screen to a block or a group, which have their own room inside.
    static let edge: CGFloat = 12
    /// Round glass buttons and the fields beside them.
    static let control: CGFloat = 52
    /// A coin in front of a line.
    static let coin: CGFloat = 42
    /// Corners: soft, but a corner. The large block, a group of lines, a picture.
    static let block: CGFloat = 26
    static let group: CGFloat = 18
    static let small: CGFloat = 8
}

extension Font {
    /// Money: wide figures that stand still when they change.
    static func money(_ size: CGFloat, relativeTo style: TextStyle = .largeTitle, weight: Weight = .bold) -> Font {
        .system(size: UIFontMetrics(forTextStyle: style.ui).scaledValue(for: size), weight: weight).width(.expanded).monospacedDigit()
    }

    /// Money in a line of text.
    static func money(_ style: TextStyle, weight: Weight = .semibold) -> Font {
        .system(style, weight: weight).width(.expanded).monospacedDigit()
    }
}

private extension Font.TextStyle {
    var ui: UIFont.TextStyle {
        switch self {
        case .largeTitle: .largeTitle
        case .title: .title1
        case .title2: .title2
        case .title3: .title3
        case .headline: .headline
        case .subheadline: .subheadline
        case .callout: .callout
        case .footnote: .footnote
        case .caption: .caption1
        case .caption2: .caption2
        default: .body
        }
    }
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
