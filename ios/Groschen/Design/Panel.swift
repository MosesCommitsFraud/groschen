import SwiftUI

extension EnvironmentValues {
    /// Rows lie on a surface that says they can be touched.
    @Entry var isInPanel = false
}

/// Rows that can be touched lie together on a surface, with lines between them. What can only be read stands on the page
/// itself, so that the two are never mistaken for each other.
struct Panel<Content: View>: View {
    /// Off for something that is through: the same rows, but nothing can be changed any more.
    var isOn = true
    @ViewBuilder let content: Content

    var body: some View {
        if isOn {
            VStack(alignment: .leading, spacing: 0) {
                Group(subviews: content) { rows in
                    ForEach(rows) { row in
                        if row.id != rows.first?.id { Color.coin.frame(height: 1).padding(.leading, 16).accessibilityHidden(true) }
                        row
                    }
                }
            }
            .environment(\.isInPanel, true)
            .background(Color.tile)
            .clipShape(.rect(cornerRadius: Metrics.key, style: .continuous))
        } else {
            VStack(alignment: .leading, spacing: 0) { content }
        }
    }
}

/// The room at both sides of a row.
private struct RowInset: ViewModifier {
    @Environment(\.isInPanel) private var isInPanel

    func body(content: Content) -> some View { content.padding(.horizontal, isInPanel ? 16 : Metrics.margin - Metrics.edge) }
}

extension View {
    func rowInset() -> some View { modifier(RowInset()) }

    /// For a symbol that can be touched and stands on the page itself.
    func roundKey() -> some View {
        font(.system(size: 17)).foregroundStyle(.ink).frame(width: 38, height: 38).background(Color.tile, in: .circle)
    }
}
