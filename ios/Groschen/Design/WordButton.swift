import SwiftUI

/// A word in a line of text that can be tapped: larger to hit than it looks, without moving the lines apart.
struct WordButton: ButtonStyle {
    private static let around = CGSize(width: 12, height: 14)

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .fontWeight(.semibold)
            .foregroundStyle(.actionText)
            .opacity(configuration.isPressed ? 0.4 : 1)
            .padding(.horizontal, Self.around.width)
            .padding(.vertical, Self.around.height)
            .contentShape(.rect)
            .padding(.horizontal, -Self.around.width)
            .padding(.vertical, -Self.around.height)
    }
}

extension ButtonStyle where Self == WordButton {
    static var word: WordButton { WordButton() }
}
