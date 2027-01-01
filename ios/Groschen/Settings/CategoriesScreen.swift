import GroschenCore
import SwiftUI

/// The kinds of expenses there are. Everybody can add one; those of the company are changed by an admin.
struct CategoriesScreen: View {
    @Environment(Store.self) private var store
    @State private var edits: GroschenCore.Category?

    var body: some View {
        let all = store.categories, retired = all.filter(\.retired)
        SettingsPage(title: "Kategorien") {
            ForEach(all.filter { !$0.retired }, id: \.id) { row($0) }
            if !retired.isEmpty {
                SectionHead(text: "Ausgeblendet")
                ForEach(retired, id: \.id) { row($0) }
            }
            if !store.home.admin { Note(text: store.home.alone ? "Die mitgelieferten ändert später dein Admin." : "Eine neue sehen alle in der Firma. Ändern kann sie dann dein Admin.").padding(.top, 10) }
        }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                Button("Neue Kategorie", glyph: .plus) { edits = GroschenCore.Category(id: "", name: "", icon: Glyph.tag.rawValue, retired: false, editable: true) }
            }
        }
        .sheet(item: $edits) { CategoryEditor(category: $0) }
    }

    private func row(_ category: GroschenCore.Category) -> some View {
        Tappable(isEnabled: category.editable) { edits = category } label: {
            HStack(spacing: 14) {
                Coin(glyph: .category(category.icon), size: 44).opacity(category.retired ? 0.5 : 1)
                Text(category.name).fontWeight(.semibold).frame(maxWidth: .infinity, alignment: .leading)
                if category.editable { Glyph.pencil.image.roundKey().accessibilityHidden(true) }
            }
            .foregroundStyle(.ink)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
            .padding(.vertical, 7)
        }
    }
}

extension GroschenCore.Category: @retroactive Identifiable {}

/// A name and an icon; the coin above shows what comes out of it.
private struct CategoryEditor: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var size
    @Environment(Store.self) private var store
    @State var category: GroschenCore.Category
    @State private var isBusy = false
    @FocusState private var isWriting: Bool

    private var isNew: Bool { category.id.isEmpty }

    var body: some View {
        NavigationStack {
            VStack(spacing: 16) {
                Coin(glyph: .category(category.icon), size: 84, ground: .chosen)
                TextField("Name", text: $category.name, prompt: Text("Name").foregroundStyle(Color.muted))
                    .font(.text(.title3, .semibold))
                    .multilineTextAlignment(.center)
                    .focused($isWriting)
                    .submitLabel(.done)
                    .padding(.horizontal, 16)
                    .frame(minHeight: 56)
                    .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                    .padding(.horizontal, Metrics.edge)
                ScrollView { icons }
                    .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
                    .contentMargins(.vertical, 4, for: .scrollContent)
                    .scrollDismissesKeyboard(.immediately)
                Button(isNew ? "Anlegen" : "Fertig") { save(category) }
                    .buttonStyle(.big)
                    .disabled(category.name.isBlank || isBusy)
                    .padding(.horizontal, Metrics.edge)
                    .padding(.bottom, 10)
            }
            .padding(.top, 4)
            .navigationTitle(isNew ? "Neue Kategorie" : "Kategorie")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", glyph: .close, role: .cancel) { dismiss() } }
                if !isNew {
                    ToolbarItem(placement: .topBarTrailing) {
                        Button(category.retired ? "Einblenden" : "Ausblenden") {
                            var new = category
                            new.retired.toggle()
                            save(new)
                        }
                        .disabled(isBusy)
                    }
                }
            }
        }
        .foregroundStyle(.ink)
        .calmSheet([.large])
        .onAppear { isWriting = isNew && !Launch.opens("icons") }
    }

    private var icons: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: size.isAccessibilitySize ? 4 : 6), spacing: 8) {
            ForEach(Glyph.forCategories, id: \.glyph) { glyph, name in
                let isOn = glyph.rawValue == category.icon
                Button { category.icon = glyph.rawValue } label: {
                    glyph.solid
                        .font(.system(size: 24))
                        .foregroundStyle(isOn ? Color.onAction : .ink)
                        .frame(maxWidth: .infinity, minHeight: 52)
                        .background(isOn ? Color.action : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                }
                .buttonStyle(.pressed)
                .accessibilityLabel(name)
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
        .sensoryFeedback(.selection, trigger: category.icon)
    }

    private func save(_ new: GroschenCore.Category) {
        Keyboard.close()
        if isNew {
            if store.attempt({ _ = try store.core.addCategory(name: new.name, icon: new.icon) }) { dismiss() }
            return
        }
        isBusy = true
        Task {
            do {
                try await store.core.changeCategory(category: new)
                await store.exchange()
                dismiss()
            } catch {
                store.failure = message(of: error)
            }
            isBusy = false
        }
    }
}
