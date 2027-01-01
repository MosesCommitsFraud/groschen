import SwiftUI

extension Color {
    private static func pair(_ light: UInt32, _ dark: UInt32) -> Color {
        func rgb(_ c: UInt32) -> UIColor {
            UIColor(red: Double(c >> 16 & 0xFF) / 255, green: Double(c >> 8 & 0xFF) / 255, blue: Double(c & 0xFF) / 255, alpha: 1)
        }
        let (light, dark) = (rgb(light), rgb(dark))
        // while something moves, SwiftUI asks for it on a thread of its own
        return Color(uiColor: UIColor { @Sendable traits in traits.userInterfaceStyle == .dark ? dark : light })
    }

    // The look in one place, the same as on the desktop: green is the till, a receipt is a coin, yellow means you.

    /// The page itself.
    static let paper = pair(0xFFFFFF, 0x0F1714)
    /// Something on the page that can be touched or belongs together.
    static let tile = pair(0xEEF2ED, 0x1B2622)
    /// The same under the finger.
    static let pressed = pair(0xDFE8DF, 0x27362F)
    static let ink = pair(0x14261F, 0xEEF2EC)
    static let muted = pair(0x55655E, 0x9DADA5)
    static let line = pair(0xDFE8DF, 0x27362F)
    /// The green of the icon. The same in light and dark: what stands on it is cream.
    static let brand = pair(0x1D4B3E, 0x1D4B3E)
    static let cream = pair(0xF4EBDD, 0xF4EBDD)
    /// Second to the cream on the green.
    static let mint = pair(0xB9CDC2, 0xB9CDC2)
    /// Only for what waits for the person.
    static let yellow = pair(0xF7C244, 0xF7C244)
    /// On yellow.
    static let onYellow = pair(0x14261F, 0x14261F)
    /// A coin on the page, and one that has been checked.
    static let coin = pair(0xEBDCBF, 0xF4EBDD)
    static let coinDone = pair(0x1D4B3E, 0x3B7A66)
    /// A checked one on the green itself.
    static let tillCoin = pair(0x3B7A66, 0x3B7A66)
    /// The head of a receipt that is open.
    static let openHead = pair(0xF4EBDD, 0x2A3B34)
    /// Yellow as a colour for words: only the dark has enough contrast for it.
    static let attention = pair(0x7A5200, 0xF7C244)
    static let danger = pair(0xB3261E, 0xF2877E)
    /// On the accent colour.
    static let onAccent = pair(0xF4EBDD, 0x14261F)
}

extension ShapeStyle where Self == Color {
    static var attention: Color { .attention }
    static var danger: Color { .danger }
    static var onAccent: Color { .onAccent }
    static var ink: Color { .ink }
    static var muted: Color { .muted }
    static var cream: Color { .cream }
    static var mint: Color { .mint }
}

nonisolated enum Metrics {
    /// From the edge of the screen to the text, everywhere.
    static let margin: CGFloat = 20
    /// From the edge of the screen to tiles, which have their own room inside.
    static let edge: CGFloat = 16
    /// Round glass buttons and the fields beside them.
    static let control: CGFloat = 54
    /// A coin in front of a line.
    static let coin: CGFloat = 46
    /// Corners: of the coloured block at the top, of keys and buttons, of fields, of pictures.
    static let block: CGFloat = 28
    static let key: CGFloat = 16
    static let field: CGFloat = 12
    static let picture: CGFloat = 8
}

extension Font {
    /// Money and titles: wide and heavy, with figures that stand still when they change. The one place to put another typeface.
    static func wide(_ size: CGFloat, relativeTo style: TextStyle = .largeTitle, weight: Weight = .heavy) -> Font {
        .system(size: UIFontMetrics(forTextStyle: style.ui).scaledValue(for: size), weight: weight).width(.expanded).monospacedDigit()
    }

    /// The same in a line of text.
    static func wide(_ style: TextStyle, weight: Weight = .bold) -> Font {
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
        presentationDetents(heights).presentationBackground(Color.paper)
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
