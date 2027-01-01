import SwiftUI

/// The one thing to do on a page, or beside it another.
struct BigButton: ButtonStyle {
    enum Look { case main, beside, onTill }

    var look = Look.main
    @Environment(\.isEnabled) private var isEnabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.body.weight(.semibold))
            .foregroundStyle(ink)
            .frame(maxWidth: .infinity, minHeight: 56)
            .background(ground, in: .rect(cornerRadius: Metrics.key, style: .continuous))
            .contentShape(.rect)
            .opacity(isEnabled ? 1 : 0.4)
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.snappy(duration: 0.12), value: configuration.isPressed)
    }

    private var ink: Color {
        switch look {
        case .main: .onAction
        case .beside: .ink
        case .onTill: .till
        }
    }

    private var ground: Color {
        switch look {
        case .main: .action
        case .beside: .tile
        case .onTill: .onTill
        }
    }
}

extension ButtonStyle where Self == BigButton {
    static var big: BigButton { BigButton() }
    static var bigOnTill: BigButton { BigButton(look: .onTill) }
}

/// Something that can be touched on the page for amounts.
struct TillButton: ButtonStyle {
    var isChosen = false

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .fontWeight(.semibold)
            .foregroundStyle(isChosen ? Color.till : .onTill)
            .background(isChosen ? Color.tillCoin : .onTill.opacity(configuration.isPressed ? 0.22 : 0.12), in: .rect(cornerRadius: Metrics.key, style: .continuous))
            .contentShape(.rect)
    }
}

/// A row gives way in its colour.
struct PressedStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.opacity(configuration.isPressed ? 0.55 : 1)
    }
}

extension ButtonStyle where Self == PressedStyle {
    static var pressed: PressedStyle { PressedStyle() }
}
