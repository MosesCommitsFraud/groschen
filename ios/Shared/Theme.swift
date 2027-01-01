import SwiftUI

/// The one colour of the app, for what can be done and what waits for the person. Everything else is neutral.
nonisolated struct Accent {
    let light, dark: UInt32
    /// The page amounts are entered on, and the coin on it.
    let till, tillCoin: UInt32
    /// A surface with a breath of it.
    let softLight, softDark: UInt32

    static let ocean = Accent(light: 0x0B6B86, dark: 0x67B7D5, till: 0x033A4A, tillCoin: 0xD2E0E6, softLight: 0xE6EEF1, softDark: 0x1A313A)

    #if DEBUG
    /// Two more to choose from, until it is decided: `-accent smaragd`, `-accent beere`.
    private static let emerald = Accent(light: 0x0A7D57, dark: 0x61C197, till: 0x03452E, tillCoin: 0xD3E4DB, softLight: 0xE7F0EB, softDark: 0x1B362C)
    private static let berry = Accent(light: 0xA3265C, dark: 0xFC79A7, till: 0x5B1131, tillCoin: 0xF1D4DC, softLight: 0xF8E7EC, softDark: 0x42202D)
    static let current = ["smaragd": emerald, "beere": berry][UserDefaults.standard.string(forKey: "accent") ?? ""] ?? ocean
    #else
    static let current = ocean
    #endif
}

extension Color {
    private static func pair(_ light: UInt32, _ dark: UInt32) -> Color {
        func rgb(_ c: UInt32) -> UIColor {
            UIColor(red: Double(c >> 16 & 0xFF) / 255, green: Double(c >> 8 & 0xFF) / 255, blue: Double(c & 0xFF) / 255, alpha: 1)
        }
        let (light, dark) = (rgb(light), rgb(dark))
        // while something moves, SwiftUI asks for it on a thread of its own
        return Color(uiColor: UIColor { @Sendable traits in traits.userInterfaceStyle == .dark ? dark : light })
    }

    /// The page itself.
    static let paper = pair(0xFFFFFF, 0x141617)
    /// What belongs together on a page.
    static let side = pair(0xF5F6F7, 0x1A1D1E)
    /// Something that can be touched, and the same under the finger.
    static let tile = pair(0xF1F3F4, 0x222628)
    static let pressed = pair(0xE5E9EA, 0x2C3133)
    static let ink = pair(0x15191A, 0xEFF1F2)
    static let muted = pair(0x596164, 0x9BA4A7)
    static let line = pair(0xE4E8E9, 0x272C2E)
    /// A receipt is a coin: one that is open, and one that is through.
    static let coin = pair(0xE1E5E7, 0x353B3E)
    static let onCoin = pair(0x2C3335, 0xE6EAEB)
    static let done = pair(0x363D40, 0xA2ABAE)
    static let onDone = pair(0xFFFFFF, 0x141617)
    /// What can be done, and what waits for the person.
    static let action = pair(Accent.current.light, Accent.current.dark)
    static let onAction = pair(0xFFFFFF, 0x101213)
    static let soft = pair(Accent.current.softLight, Accent.current.softDark)
    /// The page an amount is entered on. The same in light and dark: what stands on it is white.
    static let till = pair(Accent.current.till, Accent.current.till)
    static let onTill = Color.white
    static let tillCoin = pair(Accent.current.tillCoin, Accent.current.tillCoin)
    static let danger = pair(0xB3261E, 0xF2877E)
}

extension ShapeStyle where Self == Color {
    static var danger: Color { .danger }
    static var action: Color { .action }
    static var onAction: Color { .onAction }
    static var ink: Color { .ink }
    static var muted: Color { .muted }
    static var onTill: Color { .onTill }
}

nonisolated enum Metrics {
    /// From the edge of the screen to the text, everywhere.
    static let margin: CGFloat = 20
    /// From the edge of the screen to tiles, which have their own room inside.
    static let edge: CGFloat = 16
    /// Round glass buttons and the fields beside them.
    static let control: CGFloat = 54
    /// A coin in front of a line.
    static let coin: CGFloat = 40
    /// Corners: of surfaces, of keys and buttons, of fields, of pictures.
    static let panel: CGFloat = 18
    static let key: CGFloat = 14
    static let field: CGFloat = 12
    static let picture: CGFloat = 8
}

extension Font {
    /// Money and titles, with figures that stand still when they change. The one place to put another typeface.
    static func figure(_ size: CGFloat, relativeTo style: TextStyle = .largeTitle, weight: Weight = .semibold) -> Font {
        .system(size: UIFontMetrics(forTextStyle: style.ui).scaledValue(for: size), weight: weight).monospacedDigit()
    }

    /// The same in a line of text.
    static func figure(_ style: TextStyle, weight: Weight = .semibold) -> Font {
        .system(style, weight: weight).monospacedDigit()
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
