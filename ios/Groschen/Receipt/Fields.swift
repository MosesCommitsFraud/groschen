import GroschenCore
import SwiftUI

/// Text that is edited where it stands. Saved when the field is left.
struct InlineText: View {
    @Environment(\.dynamicTypeSize) private var size
    let value: String
    let prompt: String
    let isEditable: Bool
    var alignment = TextAlignment.leading
    /// Returns whether it was accepted.
    let save: (String) -> Bool
    @State private var draft = ""
    @FocusState private var isEditing: Bool

    var body: some View {
        TextField(prompt, text: $draft, axis: .vertical)
            .lineLimit(1...5)
            .multilineTextAlignment(size.isAccessibilitySize ? .leading : alignment)
            .focused($isEditing)
            .disabled(!isEditable)
            .submitLabel(.done)
            .onChange(of: draft) { _, now in
                // in a field that grows, return would make a new line
                guard isEditing, now.contains("\n") else { return }
                draft = now.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces)
                isEditing = false
            }
            .onChange(of: value, initial: true) { _, now in if !isEditing { draft = now } }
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
            .onChange(of: isEditing) { _, now in
                if now { draft = raw } else { commit() }
            }
            .onDisappear { if isEditing { commit() } }
            .toolbar {
                if isEditing {
                    // the number pad has no key for this
                    ToolbarItemGroup(placement: .keyboard) {
                        Spacer()
                        Button("Fertig") { isEditing = false }.fontWeight(.semibold)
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
                        .buttonStyle(.borderless)
                        .fontWeight(.semibold)
                        .accessibilityLabel("\(field.label) stimmt")
                }
            }
            .font(.subheadline)
        }
    }
}

/// Name on the left, value on the right. What can be changed has the accent colour.
struct FieldRow<Value: View>: View {
    @Environment(\.dynamicTypeSize) private var size
    let receipt: ReceiptInfo
    let field: FieldInfo
    @ViewBuilder let value: Value

    var body: some View {
        // large type needs the whole width for each
        let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 16))
        VStack(alignment: size.isAccessibilitySize ? .leading : .trailing, spacing: 4) {
            layout {
                Text(field.label).foregroundStyle(.secondary)
                value
                    .foregroundStyle(receipt.closed ? AnyShapeStyle(.primary) : AnyShapeStyle(.tint))
                    .frame(maxWidth: .infinity, alignment: size.isAccessibilitySize ? .leading : .trailing)
            }
            Doubt(receipt: receipt, field: field)
        }
        .padding(.vertical, 13)
        .frame(maxWidth: .infinity, alignment: .leading)
        .overlay(alignment: .bottom) { Hairline() }
        .padding(.horizontal, Metrics.margin)
    }
}

/// A value from a list. The arrows say that there is one.
struct ChoiceLabel: View {
    let text: String
    let isEditable: Bool

    var body: some View {
        HStack(spacing: 5) {
            Text(text.isEmpty ? (isEditable ? "Wählen" : "–") : text)
                .foregroundStyle(text.isEmpty ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.foreground))
                .multilineTextAlignment(.trailing)
            if isEditable {
                Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.semibold)).foregroundStyle(.tertiary).accessibilityHidden(true)
            }
        }
        .contentShape(.rect)
    }
}

struct ChoiceField: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let field: FieldInfo
    let choices: [Choice]

    var body: some View {
        let chosen = Binding {
            field.raw
        } set: { new in
            store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: field.field, text: new)]) }
        }
        FieldRow(receipt: receipt, field: field) {
            if receipt.closed {
                ChoiceLabel(text: field.text, isEditable: false)
            } else {
                Menu {
                    Picker(field.label, selection: chosen) {
                        ForEach(choices, id: \.id) { Text($0.name).tag($0.id) }
                        // no longer offered, but still what it is
                        if !field.raw.isEmpty, !choices.contains(where: { $0.id == field.raw }) { Text(field.text.isEmpty ? "Unbekannt" : field.text).tag(field.raw) }
                        Text("Keine Angabe").tag("")
                    }
                } label: {
                    ChoiceLabel(text: field.text, isEditable: true)
                }
                .accessibilityLabel(field.label)
                .accessibilityValue(field.text)
            }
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
    let receipt: ReceiptInfo
    let field: FieldInfo
    @State private var isOpen = false

    var body: some View {
        let day = Binding {
            Date(isoDay: field.raw) ?? .now
        } set: { new in
            isOpen = false
            store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: .date, text: new.isoDay)]) }
        }
        VStack(spacing: 0) {
            FieldRow(receipt: receipt, field: field) {
                Button { isOpen.toggle() } label: {
                    Text(field.text.isEmpty ? (receipt.closed ? "–" : "Ergänzen") : field.text)
                        .foregroundStyle(field.text.isEmpty ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.foreground))
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(receipt.closed)
                .accessibilityLabel(field.label)
                .accessibilityValue(field.text)
            }
            if isOpen {
                DatePicker(field.label, selection: day, in: ...Date.now.addingTimeInterval(86_400), displayedComponents: .date)
                    .datePickerStyle(.graphical)
                    .labelsHidden()
                    .padding(.horizontal, Metrics.margin - 8)
                    .transition(.opacity)
            }
        }
        .animation(.snappy, value: isOpen)
    }
}
