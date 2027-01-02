import GroschenCore
import SwiftUI

/// What a coin says about its receipt. It does so by its shape as well as by its colour.
enum CoinState: Equatable {
    /// Pale, with a receipt on it: nothing is known yet. It turns over once it has been read.
    case reading
    case open
    /// In the one colour: the person has to do something.
    case needed
    /// A second coin has come.
    case checked
    /// Three coins, the row of the icon.
    case refunded
    /// Crossed out: nothing is paid for it.
    case rejected

    /// Coins that lie behind the first.
    var behind: Int {
        switch self {
        case .checked: 1
        case .refunded: 2
        default: 0
        }
    }
}

extension ReceiptRow {
    var coin: CoinState {
        switch status {
        case .reading: .reading
        case .question: .needed
        case .open: toFill || attention ? .needed : .open
        case .checked: .checked
        case .refunded: .refunded
        case .rejected: .rejected
        }
    }
}

extension ReceiptInfo {
    var coin: CoinState {
        switch status {
        case .reading: isForHand ? .needed : .reading
        case .question: .needed
        case .open: toFill || !taxDoubt.isEmpty || fields.contains { !$0.doubt.isEmpty } || hints.contains(where: \.warning) ? .needed : .open
        case .checked: .checked
        case .refunded: .refunded
        case .rejected: .rejected
        }
    }
}

extension CoinState {
    init(trip status: Status) {
        self = switch status {
        case .question: .needed
        case .checked: .checked
        case .refunded: .refunded
        case .rejected: .rejected
        case .open, .reading: .open
        }
    }

    /// For VoiceOver, where no word stands beside the coin.
    var word: String {
        switch self {
        case .reading: "Wird gelesen"
        case .open: "Offen"
        case .needed: "Du bist dran"
        case .checked: "Geprüft"
        case .refunded: "Erstattet"
        case .rejected: "Abgelehnt"
        }
    }
}

/// A receipt is a coin: what it was for stands on it, and how far it has come is what it looks like.
struct Coin: View {
    /// What the coin lies on decides its colours.
    enum Ground { case paper, action, chosen }

    let glyph: Glyph
    var state = CoinState.open
    var size = Metrics.coin
    var ground = Ground.paper
    /// In front of a line it takes as much room as three, so that the words begin below each other.
    var isInColumn = false
    @Environment(\.accessibilityReduceMotion) private var isCalm
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1
    /// What is seen; follows `state` while the coin stands on its edge.
    @State private var shown: CoinState?
    @State private var turn: CGFloat = 1

    /// How far the next coin looks out, as a part of the size.
    nonisolated static let step: CGFloat = 0.24

    var body: some View {
        let state = shown ?? state
        // grows with the type, but a coin three times as large would leave no room for the line
        let side = size * min(scale, 1.35), behind = state.behind
        ZStack(alignment: .leading) {
            ForEach((0..<behind).reversed(), id: \.self) { i in
                Crescent(gap: 0.07)
                    .fill(colour(of: state))
                    .frame(width: side, height: side)
                    .offset(x: side * Self.step * CGFloat(i + 1))
                    .transition(.move(edge: .leading).combined(with: .opacity))
            }
            ZStack {
                Circle().fill(colour(of: state))
                sign(of: state).font(.system(size: side * 0.47)).foregroundStyle(mark(of: state))
            }
            .frame(width: side, height: side)
            .scaleEffect(x: turn, y: 1 + (1 - turn) * 0.06)
        }
        .frame(width: side * (1 + Self.step * CGFloat(isInColumn ? 2 : behind)) + (isInColumn ? 4 : 0), height: side, alignment: .leading)
        .accessibilityHidden(true)
        .onChange(of: self.state) { old, _ in flip(from: old) }
    }

    private func flip(from old: CoinState) {
        guard !isCalm else { return }
        shown = old
        withAnimation(.easeIn(duration: 0.16)) { turn = 0.02 } completion: {
            shown = nil
            withAnimation(.easeOut(duration: 0.2)) { turn = 1 }
        }
    }

    private func colour(of state: CoinState) -> Color {
        switch (ground, state) {
        case (.action, _): .onAction
        case (.chosen, _): .action
        case (_, .checked), (_, .refunded): .done
        case (_, .needed): .action
        case (_, .reading): .tile
        default: .coin
        }
    }

    private func sign(of state: CoinState) -> Image {
        switch state {
        case .reading: Glyph.receipt.image
        case .rejected: Glyph.close.image
        default: glyph.solid
        }
    }

    private func mark(of state: CoinState) -> Color {
        switch (ground, state) {
        case (.action, _): .action
        case (.chosen, _): .onAction
        case (_, .checked), (_, .refunded): .onDone
        case (_, .needed): .onAction
        case (_, .reading): .muted
        default: .onCoin
        }
    }
}

/// What can be seen of a coin that lies behind another.
private nonisolated struct Crescent: Shape {
    /// Between the two, as a part of the size.
    let gap: CGFloat

    func path(in rect: CGRect) -> Path {
        let front = rect.offsetBy(dx: -rect.width * Coin.step, dy: 0).insetBy(dx: -rect.width * gap, dy: -rect.width * gap)
        return Path(ellipseIn: rect).subtracting(Path(ellipseIn: front))
    }
}
