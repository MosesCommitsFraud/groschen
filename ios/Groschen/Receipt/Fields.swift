import GroschenCore
import SwiftUI

/// Text that is edited where it stands. Saved when the field is left.
struct InlineText: View {
    @Environment(\.dynamicTypeSize) private var size
    let value: String
    let prompt: String
    let isEditable: Bool
    var alignment = TextAlignment.leading
    /// Turns true when it is to be filled in now.
    var isNext = false
    /// Returns whether it was accepted.
    let save: (String) -> Bool
    @State private var draft = ""
    @FocusState private var isEditing: Bool

    var body: some View {
        let side = size.isAccessibilitySize ? TextAlignment.leading : alignment
        // A field that grows may report a height of several lines too many as soon as the keyboard has moved the page.
        // So a text that is not seen gives the height, and the field lies on it.
        Text(draft.isEmpty ? prompt : draft)
            .lineLimit(5)
            .multilineTextAlignment(side)
            .frame(maxWidth: .infinity, alignment: side == .trailing ? .trailing : .leading)
            .hidden()
            .overlay(alignment: .top) {
                TextField(prompt, text: $draft, axis: .vertical)
                    .lineLimit(1...5)
                    .multilineTextAlignment(side)
                    .focused($isEditing)
                    .disabled(!isEditable)
                    .submitLabel(.done)
            }
            .onChange(of: draft) { _, now in
                // in a field that grows, return would make a new line
                guard isEditing, now.contains("\n") else { return }
                draft = now.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces)
                isEditing = false
            }
            .onChange(of: value, initial: true) { _, now in if !isEditing { draft = now } }
            .onChange(of: isNext, initial: true) { _, now in if now { isEditing = true } }
            .onChange(of: isEditing) { _, now in if !now { commit() } }
            .onDisappear(perform: commit)
    }

    private func commit() {
        if draft != value, !save(draft) { draft = value }
    }
}

/// An amount: with its currency while it stands there, bare while it is typed.
struct InlineAmount: View {
    @Environment(\.dynamicTypeSize) private var size
    let text: String
    let raw: String
    var prompt = "Betrag"
    let isEditable: Bool
    var alignment = TextAlignment.leading
    /// Turns true when it is to be filled in now.
    var isNext = false
    /// Leads to the next field; nil = there is none.
    var goOn: (() -> Void)?
    let save: (String) -> Bool
    @State private var draft = ""
    @FocusState private var isEditing: Bool

    var body: some View {
        TextField(prompt, text: $draft)
            .keyboardType(.decimalPad)
            .monospacedDigit()
            .multilineTextAlignment(size.isAccessibilitySize ? .leading : alignment)
            .focused($isEditing)
            .disabled(!isEditable)
            .fixedSize(horizontal: alignment == .leading, vertical: false)
            .onChange(of: text, initial: true) { _, now in if !isEditing { draft = now } }
            .onChange(of: isNext, initial: true) { _, now in if now { isEditing = true } }
            .onChange(of: isEditing) { _, now in
                if now { draft = raw } else { commit() }
            }
            .onDisappear { if isEditing { commit() } }
            .toolbar {
                if isEditing {
                    // the number pad has no key for this
                    ToolbarItemGroup(placement: .keyboard) {
                        Spacer()
                        // not in the size of the amount, which it would take over
                        Button(goOn == nil ? "Fertig" : "Weiter") {
                            isEditing = false
                            goOn?()
                        }
                        .font(.body.weight(.semibold))
                    }
                }
            }
    }

    private func commit() {
        if draft != raw { _ = save(draft) }
        draft = text
    }
}

/// Why a value is doubtful, and the way to say that it is right.
struct Doubt: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let field: FieldInfo

    var body: some View {
        if !field.doubt.isEmpty {
            HStack(alignment: .firstTextBaseline, spacing: 12) {
                Text(field.doubt).foregroundStyle(.attention)
                if !receipt.closed {
                    Button("Stimmt") { store.attempt { try store.core.confirm(receipt: receipt.id, field: field.field) } }
                        .buttonStyle(.word)
                        .accessibilityLabel("\(field.label) stimmt")
                }
            }
            .font(.subheadline)
        }
    }
}

/// Name on the left, value on the right. What can be changed has the accent colour.
struct FormRow<Value: View, Note: View>: View {
    @Environment(\.dynamicTypeSize) private var size
    let label: String
    let isEditable: Bool
    @ViewBuilder let value: Value
    @ViewBuilder let note: Note

    var body: some View {
        // large type needs the whole width for each
        let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 16))
        VStack(alignment: size.isAccessibilitySize ? .leading : .trailing, spacing: 4) {
            layout {
                Text(label).foregroundStyle(.secondary)
                value
                    .foregroundStyle(isEditable ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
                    .frame(maxWidth: .infinity, alignment: size.isAccessibilitySize ? .leading : .trailing)
            }
            note
        }
        .padding(.vertical, 13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay(alignment: .bottom) { Hairline() }
        .padding(.horizontal, Metrics.margin)
    }
}

extension FormRow where Note == EmptyView {
    init(label: String, isEditable: Bool, @ViewBuilder value: () -> Value) {
        self.init(label: label, isEditable: isEditable, value: value) {}
    }
}

/// A field of a receipt, with what is doubtful about it.
struct FieldRow<Value: View>: View {
    let receipt: ReceiptInfo
    let field: FieldInfo
    @ViewBuilder let value: Value

    var body: some View {
        FormRow(label: field.label, isEditable: !receipt.closed) { value } note: { Doubt(receipt: receipt, field: field) }
    }
}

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

/// A value from a list. The arrows say that there is one.
struct ChoiceLabel: View {
    @Environment(\.dynamicTypeSize) private var size
    let text: String
    let isEditable: Bool

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 5) {
            Text(text.isEmpty ? (isEditable ? "Wählen" : "–") : text)
                .foregroundStyle(text.isEmpty ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.foreground))
                .multilineTextAlignment(size.isAccessibilitySize ? .leading : .trailing)
            if isEditable {
                Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.semibold)).foregroundStyle(.tertiary).accessibilityHidden(true)
            }
        }
        .contentShape(.rect)
    }
}

struct ChoiceMenu: View {
    let label: String
    /// Id of the choice, and its name.
    let value: String
    let text: String
    let choices: [Choice]
    let isEditable: Bool
    let choose: (String) -> Void

    var body: some View {
        if isEditable {
            Menu {
                Picker(label, selection: Binding { value } set: { choose($0) }) {
                    ForEach(choices, id: \.id) { Text($0.name).tag($0.id) }
                    // no longer offered, but still what it is
                    if !value.isEmpty, !choices.contains(where: { $0.id == value }) { Text(text.isEmpty ? "Unbekannt" : text).tag(value) }
                    Text("Keine Angabe").tag("")
                }
            } label: {
                ChoiceLabel(text: text, isEditable: true)
            }
            .accessibilityLabel(label)
            .accessibilityValue(text)
        } else {
            ChoiceLabel(text: text, isEditable: false)
        }
    }
}

struct ChoiceField: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let field: FieldInfo
    let choices: [Choice]

    var body: some View {
        FieldRow(receipt: receipt, field: field) {
            ChoiceMenu(label: field.label, value: field.raw, text: field.text, choices: choices, isEditable: !receipt.closed) { new in
                store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: field.field, text: new)]) }
            }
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
                            if item.id == current { Image(systemName: "checkmark").fontWeight(.semibold).foregroundStyle(.tint) }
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
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() } }
            }
        }
        .calmSheet([.medium, .large])
    }

    private func pick(_ id: String) {
        if id == current || choose(id) { dismiss() }
    }
}

/// Customers and projects are free text; what the admin keeps and what was used are suggestions.
struct ProjectButton: View {
    let text: String
    let suggestions: [Choice]
    let isEditable: Bool
    let choose: (String) -> Bool
    @State private var isOpen = Launch.opens("project")

    var body: some View {
        Tappable(isEnabled: isEditable) { isOpen = true } label: { ChoiceLabel(text: text, isEditable: isEditable) }
            .accessibilityLabel("Kunde oder Projekt")
            .accessibilityValue(text)
            .sheet(isPresented: $isOpen) {
                PickerSheet(title: "Kunde oder Projekt", choices: suggestions.map { Choice(id: $0.name, name: $0.name) }, current: text, allowsNew: true, none: "Keine Angabe", choose: choose)
            }
    }
}

struct TextFieldRow: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let field: FieldInfo

    var body: some View {
        FieldRow(receipt: receipt, field: field) {
            InlineText(value: field.raw, prompt: receipt.closed ? "–" : "Ergänzen", isEditable: !receipt.closed, alignment: .trailing) { text in
                store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: field.field, text: text)]) }
            }
            .accessibilityLabel(field.label)
        }
    }
}

struct AmountRow: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let field: FieldInfo

    var body: some View {
        FieldRow(receipt: receipt, field: field) {
            InlineAmount(text: field.text, raw: field.raw, prompt: receipt.closed ? "–" : "Ergänzen", isEditable: !receipt.closed, alignment: .trailing) { text in
                store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: field.field, text: text)]) }
            }
            .accessibilityLabel(field.label)
        }
    }
}

/// The date opens a calendar below itself.
struct DateRow: View {
    @Environment(Store.self) private var store
    @Environment(\.dynamicTypeSize) private var size
    let receipt: ReceiptInfo
    let field: FieldInfo
    @State private var isOpen = Launch.opens("date")

    var body: some View {
        let day = Binding {
            Date(isoDay: field.raw) ?? .now
        } set: { new in
            isOpen = false
            store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: .date, text: new.isoDay)]) }
        }
        let sides = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 12)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 20))
        VStack(spacing: 0) {
            FieldRow(receipt: receipt, field: field) {
                sides {
                    if field.text.isEmpty, !receipt.closed {
                        // mostly right, and the calendar takes no tap on the day it already stands on
                        Button("Heute") { day.wrappedValue = .now }.buttonStyle(.word)
                    }
                    Tappable(isEnabled: !receipt.closed) { isOpen.toggle() } label: {
                        Text(field.text.isEmpty ? (receipt.closed ? "–" : "Anderer Tag") : field.text)
                            .foregroundStyle(field.text.isEmpty ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.foreground))
                    }
                    .accessibilityLabel(field.label)
                    .accessibilityValue(field.text)
                }
            }
            if isOpen {
                DatePicker(field.label, selection: day, in: ...max(Date.now.addingTimeInterval(86_400), day.wrappedValue), displayedComponents: .date)
                    .datePickerStyle(.graphical)
                    .labelsHidden()
                    .padding(.horizontal, Metrics.margin - 8)
                    .transition(.opacity)
            }
        }
        .animation(.snappy, value: isOpen)
    }
}
