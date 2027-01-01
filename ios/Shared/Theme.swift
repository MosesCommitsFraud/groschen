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
    /// The one colour of the app: what can be done, and what waits for the person. Everything else is neutral.
    /// It is light, so what stands on it is always dark, and as a colour of text on white it has to be darker.
    static let action = pair(0x35D98F, 0x35D98F)
    static let onAction = pair(0x101213, 0x101213)
    static let actionText = pair(0x007E3B, 0x35D98F)
    static let soft = pair(0xEEFBF3, 0x28513D)
    static let danger = pair(0xB3261E, 0xF2877E)
}

extension ShapeStyle where Self == Color {
    static var danger: Color { .danger }
    static var action: Color { .action }
    static var onAction: Color { .onAction }
    static var ink: Color { .ink }
    static var muted: Color { .muted }
    static var actionText: Color { .actionText }
}

nonisolated enum Metrics {
    /// From the edge of the screen to the text, everywhere.
    static let margin: CGFloat = 20
    /// From the edge of the screen to tiles, which have their own room inside.
    static let edge: CGFloat = 16
    /// Round glass buttons and the fields beside them.
    static let control: CGFloat = 54
    /// A coin in front of a line.
    static let coin: CGFloat = 52
    /// Corners: of surfaces, of keys and buttons, of fields, of pictures.
    static let panel: CGFloat = 22
    static let key: CGFloat = 20
    static let field: CGFloat = 16
    static let picture: CGFloat = 8
}

/// Familjen Grotesk. Its figures are all of one width, so they stand still when they change.
nonisolated extension Font {
    /// Text that grows with the size set on the phone.
    static func text(_ style: TextStyle, _ weight: Weight = .regular) -> Font {
        .custom(face(weight), size: style.size, relativeTo: style)
    }

    /// Money and titles in a line of text.
    static func figure(_ style: TextStyle, weight: Weight = .semibold) -> Font { text(style, weight) }

    /// Large money.
    static func figure(_ size: CGFloat, relativeTo style: TextStyle = .largeTitle) -> Font {
        .custom(face(.semibold), size: size, relativeTo: style)
    }

    static func face(_ weight: Weight) -> String {
        switch weight {
        case .semibold, .bold: "FamiljenGroteskRoman-SemiBold"
        case .medium: "FamiljenGroteskRoman-Medium"
        default: "FamiljenGroteskRoman-Regular"
        }
    }
}

nonisolated private extension Font.TextStyle {
    /// As iOS sets them, before they grow.
    var size: CGFloat {
        switch self {
        case .largeTitle: 34
        case .title: 28
        case .title2: 22
        case .title3: 20
        case .callout: 16
        case .subheadline: 15
        case .footnote: 13
        case .caption: 12
        case .caption2: 11
        default: 17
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
