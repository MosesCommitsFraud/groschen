import GroschenCore
import SwiftUI

/// The round mark in front of a line, like a coin of the icon: what kind of thing the line is about.
struct Coin: View {
    let glyph: Glyph
    /// A larger one heads a page.
    var size = Metrics.coin
    /// On the green block the coin is cream in light and dark.
    var isOnBrand = false
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    var body: some View {
        // grows with the type, but a coin three times as large would leave no room for the line
        let side = size * min(scale, 1.35)
        glyph.image
            .font(.system(size: side * 0.48))
            .foregroundStyle(isOnBrand ? Color.brand : Color.onCoin)
            .frame(width: side, height: side)
            .background(isOnBrand ? Color.cream : Color.coin, in: .circle)
            .accessibilityHidden(true)
    }
}

/// How far a receipt has come, as the row of coins of the icon: entered, checked, refunded.
/// What the company paid itself has only two: there is nothing to give back.
struct CoinRow: View {
    /// How many of the coins are there.
    let step: Int
    var of = 3
    var isOnBrand = false
    @ScaledMetric(relativeTo: .subheadline) private var side: CGFloat = 8

    var body: some View {
        HStack(spacing: side * 0.4) {
            ForEach(0..<of, id: \.self) { i in
                Circle()
                    .fill(i < step ? (isOnBrand ? AnyShapeStyle(Color.cream) : AnyShapeStyle(.tint)) : AnyShapeStyle(isOnBrand ? Color.cream.opacity(0.28) : Color.coinEmpty))
                    .frame(width: side, height: side)
            }
        }
        .animation(.snappy, value: step)
        .accessibilityHidden(true)
    }
}

extension Status {
    /// The coins of `CoinRow` that a receipt in this state has.
    var step: Int {
        switch self {
        case .reading: 0
        case .open, .question: 1
        case .checked: 2
        case .refunded: 3
        }
    }
}

/// Lines that belong together, on a surface of their own.
struct Panel<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .background(Color.surface, in: .rect(cornerRadius: Metrics.group, style: .continuous))
            .padding(.horizontal, Metrics.edge)
    }
}

/// The word above a group.
struct PanelHead: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.subheadline.weight(.semibold))
            .foregroundStyle(.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Metrics.edge + 16)
            .padding(.top, 22)
            .padding(.bottom, 8)
            .accessibilityAddTraits(.isHeader)
    }
}

extension View {
    /// The paper everything lies on.
    func onPaper() -> some View {
        background(Color.paper.ignoresSafeArea())
    }
}
