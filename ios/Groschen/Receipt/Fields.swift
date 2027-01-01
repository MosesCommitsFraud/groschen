import GroschenCore
import SwiftUI

/// A button while something can be changed, otherwise only what it says: a disabled one would be pale.
struct Tappable<Label: View>: View {
    let isEnabled: Bool
    let action: () -> Void
    @ViewBuilder let label: Label

    var body: some View {
        if isEnabled {
            Button(action: action) { label.contentShape(.rect) }.buttonStyle(.plain)
        } else {
            label
        }
    }
}

/// One of a few, large enough to hit without looking.
struct ChoiceStep: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let choices: [Choice]
    /// Id of the choice.
    let current: String
    var glyph: (String) -> Glyph?
    let choose: (String) -> Bool

    var body: some View {
        StepSheet(title: title, heights: [.medium, .large]) {
            ScrollView {
                VStack(spacing: 8) {
                    ForEach(choices + [Choice(id: "", name: "Keine Angabe")], id: \.id) { item in
                        let isOn = item.id == current
                        Button { if isOn || choose(item.id) { dismiss() } } label: {
                            HStack(spacing: 14) {
                                if let glyph = glyph(item.id) { glyph.image.font(.title3).frame(width: 28) }
                                Text(item.name).fontWeight(.semibold).multilineTextAlignment(.leading)
                                Spacer(minLength: 0)
                                if isOn { Glyph.check.image }
                            }
                            .foregroundStyle(isOn ? Color.onAccent : .ink)
                            .padding(.horizontal, 16)
                            .frame(maxWidth: .infinity, minHeight: 56)
                            .background(isOn ? Color.accentColor : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                        }
                        .buttonStyle(.pressed)
                        .accessibilityAddTraits(isOn ? .isSelected : [])
                    }
                }
            }
            .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
            .contentMargins(.vertical, 8, for: .scrollContent)
        }
    }
}

/// The kinds of expenses, each with the coin it gives the receipt.
struct CategoryStep: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var size
    let choices: [Choice]
    let current: String
    let choose: (String) -> Bool

    var body: some View {
        StepSheet(title: "Kategorie", heights: [.medium, .large]) {
            ScrollView {
                LazyVGrid(columns: Array(repeating: GridItem(.flexible(), alignment: .top), count: size.isAccessibilitySize ? 1 : 3), spacing: 18) {
                    ForEach(choices, id: \.id) { item in
                        let isOn = item.id == current
                        Button { if choose(isOn ? "" : item.id) { dismiss() } } label: {
                            VStack(spacing: 8) {
                                Coin(glyph: .category(item.id), size: 60, ground: isOn ? .chosen : .paper)
                                Text(item.name).font(.subheadline.weight(isOn ? .semibold : .regular)).foregroundStyle(.ink).multilineTextAlignment(.center)
                            }
                            .frame(maxWidth: .infinity)
                            .contentShape(.rect)
                        }
                        .buttonStyle(.pressed)
                        .accessibilityAddTraits(isOn ? .isSelected : [])
                    }
                }
            }
            .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
            .contentMargins(.vertical, 12, for: .scrollContent)
        }
    }
}

/// Picks one of many by searching. What is not there can be entered, where that makes sense.
struct PickerSheet: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let choices: [Choice]
    /// Id of the choice.
    let current: String
    var allowsNew = false
    /// What an empty choice is called; nil = there has to be one.
    var none: String?
    /// Returns whether it was accepted.
    let choose: (String) -> Bool
    @State private var text = ""

    var body: some View {
        let wanted = text.trimmingCharacters(in: .whitespaces)
        let fitting = choices.filter { wanted.isEmpty || $0.name.localizedStandardContains(wanted) }
        NavigationStack {
            List {
                if allowsNew, !wanted.isEmpty, !choices.contains(where: { $0.name.caseInsensitiveCompare(wanted) == .orderedSame }) {
                    Button("„\(wanted)“ verwenden") { pick(wanted) }
                }
                ForEach(fitting, id: \.id) { item in
                    Button { pick(item.id) } label: {
                        HStack {
                            Text(item.name).foregroundStyle(Color.primary)
                            Spacer()
                            if item.id == current { Glyph.check.image.fontWeight(.semibold).foregroundStyle(.tint) }
                        }
                        .contentShape(.rect)
                    }
                    .accessibilityAddTraits(item.id == current ? .isSelected : [])
                }
                if let none, wanted.isEmpty, !current.isEmpty { Button(none) { pick("") }.foregroundStyle(Color.primary) }
            }
            .listStyle(.plain)
            .searchable(text: $text, placement: .navigationBarDrawer(displayMode: .always), prompt: allowsNew ? "Suchen oder neu eingeben" : "Suchen")
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", glyph: .close, role: .cancel) { dismiss() } }
            }
        }
        .calmSheet([.medium, .large])
    }

    private func pick(_ id: String) {
        if id == current || choose(id) { dismiss() }
    }
}
