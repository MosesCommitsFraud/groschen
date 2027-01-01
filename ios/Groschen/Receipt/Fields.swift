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
                    ForEach(choices + [Choice(id: "", name: "Keine Angabe", icon: "")], id: \.id) { item in
                        let isOn = item.id == current
                        Button { if isOn || choose(item.id) { dismiss() } } label: {
                            HStack(spacing: 14) {
                                if let glyph = glyph(item.id) { glyph.image.font(.text(.title3)).frame(width: 28) }
                                Text(item.name).fontWeight(.semibold).multilineTextAlignment(.leading)
                                Spacer(minLength: 0)
                                if isOn { Glyph.check.image }
                            }
                            .foregroundStyle(isOn ? Color.onAction : .ink)
                            .padding(.horizontal, 16)
                            .frame(maxWidth: .infinity, minHeight: 56)
                            .background(isOn ? Color.action : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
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

/// The kinds of expenses, each with the coin it gives the receipt. Touched again, a choice goes off.
struct CategoryGrid: View {
    @Environment(\.dynamicTypeSize) private var size
    let choices: [Choice]
    let current: String
    let choose: (String) -> Void

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 2, alignment: .top), count: size.isAccessibilitySize ? 2 : 4), spacing: 16) {
            ForEach(choices, id: \.id) { item in
                let isOn = item.id == current
                Button { choose(isOn ? "" : item.id) } label: {
                    VStack(spacing: 7) {
                        Coin(glyph: .category(item.icon), size: 62, ground: isOn ? .chosen : .paper)
                            .scaleEffect(isOn ? 1.08 : 1)
                            .animation(.spring(duration: 0.25, bounce: 0.4), value: isOn)
                        Text(item.name)
                            .font(.text(.footnote, isOn ? .semibold : .medium))
                            .foregroundStyle(.ink)
                            .lineLimit(2)
                            .minimumScaleFactor(0.75)
                            .multilineTextAlignment(.center)
                    }
                    .frame(maxWidth: .infinity)
                    .contentShape(.rect)
                }
                .buttonStyle(.pressed)
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
        .sensoryFeedback(.selection, trigger: current)
    }
}

struct CategoryStep: View {
    @Environment(\.dismiss) private var dismiss
    let choices: [Choice]
    let current: String
    let choose: (String) -> Bool

    var body: some View {
        StepSheet(title: "Kategorie", heights: [.height(500), .large]) {
            ScrollView {
                CategoryGrid(choices: choices, current: current) { if choose($0) { dismiss() } }
            }
            .contentMargins(.horizontal, 12, for: .scrollContent)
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
                            if item.id == current { Glyph.check.image.fontWeight(.semibold).foregroundStyle(.actionText) }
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
