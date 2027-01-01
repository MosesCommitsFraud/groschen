import SwiftUI

/// The one thing to do on a page, or beside it another. On a page in the one colour it is dark.
struct BigButton: ButtonStyle {
    enum Look { case main, beside, onAction, besideOnAction }

    var look = Look.main
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.figure(.body))
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .padding(.horizontal, 12)
            .foregroundStyle(ink)
            .frame(maxWidth: .infinity, minHeight: 60)
            .background(ground, in: .rect(cornerRadius: Metrics.key, style: .continuous))
            .contentShape(.rect)
            .opacity(isEnabled ? 1 : 0.5)
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.snappy(duration: 0.12), value: configuration.isPressed)
    }

    /// While it cannot be used it has no colour.
    private var shown: Look { look == .main && !isEnabled ? .beside : look }

    private var ink: Color {
        switch shown {
        case .main: .onAction
        case .beside: .ink
        case .onAction: .action
        case .besideOnAction: .onAction
        }
    }

    private var ground: Color {
        switch shown {
        case .main: .action
        case .beside: .tile
        case .onAction: .onAction
        case .besideOnAction: .onAction.opacity(0.15)
        }
    }
}

extension ButtonStyle where Self == BigButton {
    static var big: BigButton { BigButton() }
    static func big(_ look: BigButton.Look) -> BigButton { BigButton(look: look) }
}

/// A row gives way in its colour.
struct PressedStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        Pressed(label: configuration.label, isPressed: configuration.isPressed)
    }
}

/// On a surface the row darkens, elsewhere it fades.
private struct Pressed<Label: View>: View {
    @Environment(\.isInPanel) private var isInPanel
    let label: Label
    let isPressed: Bool

    var body: some View {
        label
            .opacity(isPressed && !isInPanel ? 0.55 : 1)
            .background(isPressed && isInPanel ? Color.pressed : .clear)
    }
}

extension ButtonStyle where Self == PressedStyle {
    static var pressed: PressedStyle { PressedStyle() }
}
