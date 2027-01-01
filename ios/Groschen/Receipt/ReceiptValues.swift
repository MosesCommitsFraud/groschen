import GroschenCore
import SwiftUI

/// Each value is changed in a step of its own.
enum ReceiptStep: Hashable, Identifiable {
    case text(Field), amount(Field), date, category, payment, trip, project, costCenter, currency, taxes

    var id: Self { self }

    /// For screenshots: `-opens date`.
    static var atLaunch: ReceiptStep? {
        let steps: [(String, ReceiptStep)] = [("date", .date), ("taxes", .taxes), ("project", .project), ("category", .category), ("payment", .payment), ("what", .text(.what)), ("tip", .amount(.tip))]
        return steps.first { Launch.opens($0.0) }?.1
    }
}

/// All values, in the order in which one checks a receipt.
struct ReceiptValues: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let change: (ReceiptStep) -> Void

    var body: some View {
        let needsGuests = receipt.field(.category).raw == "bewirtung", isOpen = !receipt.closed
        VStack(alignment: .leading, spacing: 14) {
            Panel(isOn: isOpen) {
                row(.what, .text(.what))
                row(.merchant, .text(.merchant))
                row(.date, .date, isRequired: true)
                row(.category, .category)
                if needsGuests || !receipt.field(.guests).raw.isEmpty { row(.guests, .text(.guests), isRequired: needsGuests) }
                row(.occasion, .text(.occasion))
                row(.payment, .payment)
            }
            Panel(isOn: isOpen) {
                row(.trip, .trip)
                row(.project, .project)
                // for whoever checks it; here only if something is odd about it
                if !receipt.field(.costCenter).doubt.isEmpty { row(.costCenter, .costCenter) }
            }
            Panel(isOn: isOpen) {
                row(taxes, .taxes)
                row(.tip, .amount(.tip))
                row(.currency, .currency)
                if receipt.foreign { row(.euro, .amount(.euro)) }
                row(.number, .text(.number))
            }
            if !receipt.spoken.isEmpty {
                SectionHead(text: "Diktat")
                Text(receipt.spoken).textSelection(.enabled).padding(.horizontal, Metrics.margin - Metrics.edge)
            }
            FileRows(receipt: receipt)
        }
    }

    private func row(_ field: Field, _ step: ReceiptStep, isRequired: Bool = false) -> some View { row(receipt.field(field), step, isRequired: isRequired) }

    private func row(_ field: FieldInfo, _ step: ReceiptStep, isRequired: Bool = false) -> some View {
        let isOpen = !receipt.closed, isMissing = isRequired && field.raw.isEmpty && receipt.coin != .reading
        return ValueRow(label: field.field == .project ? "Projekt" : field.label, text: field.text, prompt: isMissing ? "Fehlt noch" : "Hinzufügen", isNeeded: isOpen && (isMissing || !field.doubt.isEmpty),
                        action: isOpen ? { change(step) } : nil)
    }

    private var taxes: FieldInfo {
        let text = receipt.taxes.map { "\($0.label)  \($0.tax)" }.joined(separator: "\n")
        return FieldInfo(field: .taxes, label: "Steuer", text: text, raw: text, doubt: receipt.taxDoubt, source: nil)
    }
}

struct ReceiptStepSheet: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let step: ReceiptStep

    var body: some View {
        let choices = store.choices
        switch step {
        case .text(let f):
            let field = receipt.field(f)
            TextStep(title: field.label, value: field.raw, prompt: f == .what ? "Was war es?" : "") { save(f, $0) }
        case .amount(let f):
            let field = receipt.field(f)
            AmountSheet(title: field.label, raw: field.raw, currency: f == .euro ? "EUR" : receipt.currency) { save(f, $0) }
        case .date:
            DateStep(day: Date(isoDay: receipt.field(.date).raw)) { save(.date, $0.isoDay) }
        case .category:
            CategoryStep(choices: with(.category, choices.categories), current: receipt.field(.category).raw) { save(.category, $0) }
        case .payment:
            ChoiceStep(title: receipt.field(.payment).label, choices: choices.payments, current: receipt.field(.payment).raw, glyph: Self.payment) { save(.payment, $0) }
        case .trip:
            ChoiceStep(title: "Reise", choices: with(.trip, choices.trips), current: receipt.field(.trip).raw, glyph: { $0.isEmpty ? .close : .suitcase }) { save(.trip, $0) }
        case .project:
            PickerSheet(title: "Kunde oder Projekt", choices: choices.projects.map { Choice(id: $0.name, name: $0.name, icon: "") }, current: receipt.field(.project).text, allowsNew: true, none: "Keine Angabe") { save(.project, $0) }
        case .costCenter:
            PickerSheet(title: "Kostenstelle", choices: with(.costCenter, choices.costCenters), current: receipt.field(.costCenter).raw, none: "Keine Angabe") { save(.costCenter, $0) }
        case .currency:
            PickerSheet(title: "Währung", choices: Currencies.all(with: receipt.currency), current: receipt.currency) { save(.currency, $0) }
        case .taxes:
            TaxEditor(receipt: receipt)
        }
    }

    private func save(_ field: Field, _ text: String) -> Bool {
        store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: field, text: text)]) }
    }

    /// What is no longer offered is still what it is.
    private func with(_ f: Field, _ choices: [Choice]) -> [Choice] {
        let field = receipt.field(f)
        guard !field.raw.isEmpty, !choices.contains(where: { $0.id == field.raw }) else { return choices }
        return [Choice(id: field.raw, name: field.text.isEmpty ? "Unbekannt" : field.text, icon: receipt.icon)] + choices
    }

    private static func payment(_ id: String) -> Glyph {
        switch id {
        case "cash": .cash
        case "private": .card
        case "company-card": .project
        case "invoice": .bank
        default: .close
        }
    }
}

/// Files without a picture, such as an electronic invoice.
private struct FileRows: View {
    let receipt: ReceiptInfo

    var body: some View {
        let files = receipt.files.filter(\.pictures.isEmpty)
        if !files.isEmpty {
            SectionHead(text: "Dateien")
            VStack(alignment: .leading, spacing: 0) {
                ForEach(files, id: \.id) { file in
                    HStack(spacing: 12) {
                        Glyph.document.image.foregroundStyle(.muted).accessibilityHidden(true)
                        Text(file.name).lineLimit(1).truncationMode(.middle)
                        Spacer()
                        Text(file.size).foregroundStyle(.muted).monospacedDigit()
                    }
                    .padding(.horizontal, Metrics.margin - Metrics.edge)
                    .frame(minHeight: 48)
                }
            }
        }
    }
}
