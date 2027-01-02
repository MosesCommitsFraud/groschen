import SwiftUI

/// Pull to refresh for a page that begins with a large amount: the wheel of the system would turn in the middle of it.
/// Here the coin in the bar above shows how far it is, and that something is going on.
struct Pull: ViewModifier {
    private static let far: CGFloat = 70
    let work: () async -> Void
    @State private var pull: CGFloat = 0
    @State private var isBusy = false

    func body(content: Content) -> some View {
        content
            .onScrollGeometryChange(for: CGFloat.self) { max(0, -($0.contentOffset.y + $0.contentInsets.top).rounded()) } action: { _, now in pull = now }
            .onScrollPhaseChange { old, new in
                if old == .interacting, new != .interacting, pull >= Self.far { refresh() }
            }
            .overlay(alignment: .top) {
                // in the middle of the bar, which is empty on these pages; as an item of the bar it would go with its title
                TurningCoin(size: 28, held: isBusy ? nil : pull / Self.far)
                    .scaleEffect(isBusy ? 1 : min(1, 0.5 + pull / Self.far / 2))
                    .opacity(isBusy ? 1 : min(1, pull / Self.far))
                    .animation(.snappy, value: isBusy)
                    .offset(y: -40)
                    .allowsHitTesting(false)
            }
            .sensoryFeedback(.impact(weight: .light), trigger: isBusy) { _, now in now }
            .accessibilityAction(named: "Aktualisieren", refresh)
    }

    private func refresh() {
        guard !isBusy else { return }
        isBusy = true
        Task {
            // long enough to be seen
            async let shown: ()? = try? Task.sleep(for: .seconds(0.8))
            await work()
            _ = await shown
            isBusy = false
        }
    }
}
