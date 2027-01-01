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
struct ReceiptTiles: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let change: (ReceiptStep) -> Void

    var body: some View {
        let choices = store.choices, guests = receipt.field(.guests), needsGuests = receipt.field(.category).raw == "bewirtung"
        VStack(alignment: .leading, spacing: 8) {
            FieldTile(receipt: receipt, field: receipt.field(.merchant), step: .text(.merchant), change: change)
            TilePair {
                FieldTile(receipt: receipt, field: receipt.field(.date), step: .date, isRequired: true, change: change)
                FieldTile(receipt: receipt, field: receipt.field(.category), step: .category, change: change)
            }
            if needsGuests || !guests.raw.isEmpty {
                FieldTile(receipt: receipt, field: guests, step: .text(.guests), isRequired: needsGuests, change: change)
            }
            TilePair {
                FieldTile(receipt: receipt, field: receipt.field(.occasion), step: .text(.occasion), change: change)
                FieldTile(receipt: receipt, field: receipt.field(.payment), step: .payment, change: change)
            }

            SectionHead(text: "Betrag")
            FieldTile(receipt: receipt, field: taxes, step: .taxes, change: change)
            TilePair {
                FieldTile(receipt: receipt, field: receipt.field(.tip), step: .amount(.tip), change: change)
                FieldTile(receipt: receipt, field: receipt.field(.currency), step: .currency, change: change)
            }
            if receipt.foreign { FieldTile(receipt: receipt, field: receipt.field(.euro), step: .amount(.euro), change: change) }

            SectionHead(text: "Zuordnung")
            FieldTile(receipt: receipt, field: receipt.field(.trip), step: .trip, change: change)
            FieldTile(receipt: receipt, field: receipt.field(.project), step: .project, change: change)
            if !choices.costCenters.isEmpty || !receipt.field(.costCenter).raw.isEmpty {
                FieldTile(receipt: receipt, field: receipt.field(.costCenter), step: .costCenter, change: change)
            }
            FieldTile(receipt: receipt, field: receipt.field(.number), step: .text(.number), change: change)

            if !receipt.spoken.isEmpty {
                SectionHead(text: "Diktat")
                Text(receipt.spoken).textSelection(.enabled).padding(.horizontal, Metrics.margin - Metrics.edge)
            }
            FileRows(receipt: receipt)
        }
    }

    private var taxes: FieldInfo {
        let text = receipt.taxes.map { "\($0.label)  \($0.tax)" }.joined(separator: "\n")
        return FieldInfo(field: .taxes, label: "Steuer", text: text, raw: text, doubt: receipt.taxDoubt, source: nil)
    }
}

/// A value of a receipt, with what is doubtful about it.
private struct FieldTile: View {
    let receipt: ReceiptInfo
    let field: FieldInfo
    let step: ReceiptStep
    var isRequired = false
    let change: (ReceiptStep) -> Void

    var body: some View {
        let isOpen = !receipt.closed, isMissing = isRequired && field.raw.isEmpty && receipt.coin != .reading
        Tile(label: field.label, text: field.text, prompt: isMissing ? "Fehlt noch" : "Leer", isNeeded: isOpen && (isMissing || !field.doubt.isEmpty),
             action: isOpen ? { change(step) } : nil) {
            if !field.doubt.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text(field.doubt)
                    if isOpen { Confirm(receipt: receipt, field: field) }
                }
                .font(.subheadline)
            }
        }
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
            PickerSheet(title: "Kunde oder Projekt", choices: choices.projects.map { Choice(id: $0.name, name: $0.name) }, current: receipt.field(.project).text, allowsNew: true, none: "Keine Angabe") { save(.project, $0) }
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
        return [Choice(id: field.raw, name: field.text.isEmpty ? "Unbekannt" : field.text)] + choices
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
            Panel {
                ForEach(files, id: \.id) { file in
                    HStack(spacing: 12) {
                        Glyph.document.image.foregroundStyle(.muted).accessibilityHidden(true)
                        Text(file.name).lineLimit(1).truncationMode(.middle)
                        Spacer()
                        Text(file.size).foregroundStyle(.muted).monospacedDigit()
                    }
                    .padding(.horizontal, 14)
                    .frame(minHeight: 48)
                }
            }
        }
    }
}
