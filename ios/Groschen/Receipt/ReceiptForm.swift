import GroschenCore
import SwiftUI

/// All values, in the order in which one checks a receipt.
struct ReceiptForm: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo

    var body: some View {
        let choices = store.choices
        VStack(alignment: .leading, spacing: 0) {
            Hairline().padding(.horizontal, Metrics.margin)
            TextFieldRow(receipt: receipt, field: receipt.field(.merchant))
            DateRow(receipt: receipt, field: receipt.field(.date))
            ChoiceField(receipt: receipt, field: receipt.field(.category), choices: choices.categories)
            TextFieldRow(receipt: receipt, field: receipt.field(.occasion))
            if receipt.field(.category).raw == "bewirtung" || !receipt.field(.guests).raw.isEmpty {
                TextFieldRow(receipt: receipt, field: receipt.field(.guests))
            }
            ChoiceField(receipt: receipt, field: receipt.field(.payment), choices: choices.payments)

            FormGap()
            TaxRows(receipt: receipt)
            AmountRow(receipt: receipt, field: receipt.field(.tip))
            CurrencyRow(receipt: receipt)
            if receipt.foreign { AmountRow(receipt: receipt, field: receipt.field(.euro)) }

            FormGap()
            ChoiceField(receipt: receipt, field: receipt.field(.trip), choices: choices.trips)
            ProjectRow(receipt: receipt, suggestions: choices.projects)
            if !choices.costCenters.isEmpty || !receipt.field(.costCenter).raw.isEmpty {
                ChoiceField(receipt: receipt, field: receipt.field(.costCenter), choices: choices.costCenters)
            }
            TextFieldRow(receipt: receipt, field: receipt.field(.number))

            if !receipt.spoken.isEmpty {
                FormGap()
                VStack(alignment: .leading, spacing: 4) {
                    Text("Diktat").foregroundStyle(.secondary)
                    Text(receipt.spoken).textSelection(.enabled)
                }
                .padding(.horizontal, Metrics.margin)
            }
            FileRows(receipt: receipt)
        }
    }
}

struct FormGap: View {
    var body: some View {
        Color.clear.frame(height: 30)
    }
}

/// One line per tax rate; a tap opens all of them.
private struct TaxRows: View {
    let receipt: ReceiptInfo
    @State private var isEditing = Launch.opens("taxes")

    private var field: FieldInfo {
        FieldInfo(field: .taxes, label: "Steuer", text: "", raw: "", doubt: receipt.taxDoubt, source: nil)
    }

    var body: some View {
        Tappable(isEnabled: !receipt.closed) { isEditing = true } label: {
            FieldRow(receipt: receipt, field: field) {
                VStack(alignment: .trailing, spacing: 4) {
                    ForEach(Array(receipt.taxes.enumerated()), id: \.offset) { _, tax in
                        HStack(spacing: 14) {
                            Text(tax.label)
                            Text(tax.tax)
                        }
                        .monospacedDigit()
                    }
                    if receipt.taxes.isEmpty {
                        Text(receipt.closed ? "–" : "Ergänzen").foregroundStyle(.tertiary)
                    }
                }
            }
        }
        .sheet(isPresented: $isEditing) { TaxEditor(receipt: receipt) }
    }
}

private struct CurrencyRow: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo

    private static let usual = ["EUR", "CHF", "USD", "GBP", "DKK", "SEK", "NOK", "PLN", "CZK", "HUF", "RON", "TRY", "AED", "CNY", "JPY"]

    var body: some View {
        let codes = Self.usual.contains(receipt.currency) ? Self.usual : [receipt.currency] + Self.usual
        ChoiceField(receipt: receipt, field: receipt.field(.currency), choices: codes.map { code in
            Choice(id: code, name: [code, Locale(identifier: "de_DE").localizedString(forCurrencyCode: code)].compactMap(\.self).joined(separator: "  "))
        })
    }
}

private struct ProjectRow: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let suggestions: [Choice]

    var body: some View {
        let field = receipt.field(.project)
        FieldRow(receipt: receipt, field: field) {
            ProjectButton(text: field.text, suggestions: suggestions, isEditable: !receipt.closed) { name in
                store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: .project, text: name)]) }
            }
        }
    }
}

/// Files without a picture, such as an electronic invoice.
private struct FileRows: View {
    let receipt: ReceiptInfo

    var body: some View {
        let files = receipt.files.filter(\.pictures.isEmpty)
        if !files.isEmpty {
            FormGap()
            ForEach(files, id: \.id) { file in
                HStack(spacing: 12) {
                    Image(systemName: "doc.text").foregroundStyle(.secondary).accessibilityHidden(true)
                    Text(file.name).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text(file.size).foregroundStyle(.secondary).monospacedDigit()
                }
                .padding(.vertical, 13)
                .overlay(alignment: .bottom) { Hairline() }
                .padding(.horizontal, Metrics.margin)
            }
        }
    }
}
