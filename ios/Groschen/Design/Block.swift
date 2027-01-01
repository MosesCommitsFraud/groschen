import SwiftUI

/// The coloured block at the top of a page. It reaches up under the bar; its colour tells how things stand.
struct Block<Content: View>: View {
    let state: CoinState
    /// The height of the bar above, which the content stays clear of.
    let bar: CGFloat
    @ViewBuilder let content: Content

    var body: some View {
        content
            .foregroundStyle(state.onHead)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Metrics.margin)
            .padding(.top, bar + 8)
            .padding(.bottom, 22)
            .background { Wash(state: state) }
            .clipShape(.block)
    }
}

extension CoinState {
    var head: Color {
        switch self {
        case .reading, .open: .openHead
        case .needed: .yellow
        case .checked, .refunded: .brand
        }
    }

    var onHead: Color {
        switch self {
        case .reading, .open: .ink
        case .needed: .onYellow
        case .checked, .refunded: .cream
        }
    }

    /// How a coin looks on it.
    var ground: Coin.Ground {
        switch self {
        case .reading, .open: .paper
        case .needed: .yellow
        case .checked, .refunded: .head
        }
    }
}

extension Shape where Self == UnevenRoundedRectangle {
    /// Full width, round at the bottom only.
    static var block: UnevenRoundedRectangle { .init(bottomLeadingRadius: Metrics.block, bottomTrailingRadius: Metrics.block, style: .continuous) }
}

/// A new colour spreads from the coin.
private struct Wash: View {
    @Environment(\.accessibilityReduceMotion) private var isCalm
    let state: CoinState
    @State private var before: CoinState?
    @State private var spread: CGFloat = 0

    var body: some View {
        GeometryReader { room in
            let size = hypot(room.size.width, room.size.height) * 2.1
            (before ?? state).head
            Circle()
                .fill(state.head)
                .frame(width: size, height: size)
                .scaleEffect(spread)
                .position(x: Metrics.margin + 30, y: room.size.height * 0.45)
        }
        .onChange(of: state) { old, _ in
            guard !isCalm else { return }
            (before, spread) = (old, 0)
            withAnimation(.easeInOut(duration: 0.45)) { spread = 1 } completion: { (before, spread) = (nil, 0) }
        }
    }
}

/// The one thing to do on a page, or beside it another.
struct BigButton: ButtonStyle {
    var isMain = true
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.body.weight(.semibold))
            .foregroundStyle(isMain ? Color.onAccent : .ink)
            .frame(maxWidth: .infinity, minHeight: 56)
            .background(isMain ? Color.accentColor : .tile, in: .rect(cornerRadius: Metrics.key, style: .continuous))
            .contentShape(.rect)
            .opacity(isEnabled ? 1 : 0.4)
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.snappy(duration: 0.12), value: configuration.isPressed)
    }
}

extension ButtonStyle where Self == BigButton {
    static var big: BigButton { BigButton() }
    static var bigBeside: BigButton { BigButton(isMain: false) }
}

/// A tile or a row gives way in its colour.
struct PressedStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? 0.55 : 1)
    }
}

extension ButtonStyle where Self == PressedStyle {
    static var pressed: PressedStyle { PressedStyle() }
}

extension View {
    /// A scroll view that begins at the very top of the screen with a coloured block. Pulled down, the colour goes on above it.
    func reachesUp(_ colour: Color, bar: ColorScheme?, height: CGFloat = 240) -> some View {
        modifier(ReachesUp(colour: colour, bar: bar, height: height))
    }
}

private struct ReachesUp: ViewModifier {
    let colour: Color
    /// How the bar has to look on the colour; nil = as everywhere.
    let bar: ColorScheme?
    /// Of the block below the bar, more or less.
    let height: CGFloat
    @State private var pulled: CGFloat = 0
    @State private var isPast = false
    @State private var isMoved = false

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: CGFloat.self) { max(0, -$0.contentOffset.y) } action: { _, now in pulled = now }
            .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y > height - 30 } action: { _, now in isPast = now }
            .onScrollGeometryChange(for: Bool.self) { $0.contentOffset.y > 12 } action: { _, now in isMoved = now }
            // at the top nothing lies under the bar but the colour, which needs no veil
            .scrollEdgeEffectHidden(!isMoved, for: .top)
            .scrollEdgeEffectStyle(.soft, for: .all)
            .background(alignment: .top) { colour.frame(height: pulled) }
            .ignoresSafeArea(.container, edges: .top)
            .toolbarColorScheme(isPast ? nil : bar, for: .navigationBar)
    }
}

extension CoinState {
    /// Yellow and green are the same in light and dark.
    var bar: ColorScheme? {
        switch self {
        case .needed: .light
        case .checked, .refunded: .dark
        case .open, .reading: nil
        }
    }
}
