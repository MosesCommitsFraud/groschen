import GroschenCore
import SwiftUI

/// The kinds of expenses there are. Only to look at: an admin keeps the list, in the desktop app.
struct CategoriesScreen: View {
    @Environment(Store.self) private var store

    var body: some View {
        SettingsPage(title: "Kategorien") {
            ForEach(store.choices.categories, id: \.id) { category in
                HStack(spacing: 14) {
                    Coin(glyph: .category(category.icon), size: 44)
                    Text(category.name).fontWeight(.semibold).frame(maxWidth: .infinity, alignment: .leading)
                }
                .foregroundStyle(.ink)
                .padding(.horizontal, Metrics.margin - Metrics.edge)
                .padding(.vertical, 7)
                .accessibilityElement(children: .combine)
            }
            Note(text: "Kategorien legt dein Admin fest.").padding(.top, 10)
        }
    }
}
