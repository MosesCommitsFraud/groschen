import GroschenCore
import SwiftUI

/// Rates and the amounts that belong to them. Who enters the gross amount gets net and tax worked out.
struct TaxEditor: View {
    private struct Line: Identifiable {
        let id = UUID()
        var rate: UInt32
        var gross: String
        /// As it was read, until the line is changed.
        var entry: TaxEntry?
    }

    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    @State private var lines: [Line]

    init(receipt: ReceiptInfo) {
        self.receipt = receipt
        _lines = State(initialValue: receipt.taxes.map { Line(rate: $0.rate, gross: $0.gross, entry: TaxEntry(rate: $0.rate, net: $0.net, tax: $0.tax)) })
    }

    private static let rates: [UInt32] = [1900, 700, 0]

    private func entry(_ line: Line) -> TaxEntry? {
        line.entry ?? splitTax(rate: line.rate, gross: line.gross, currency: receipt.currency)
    }

    var body: some View {
        let entries = lines.map(entry)
        NavigationStack {
            List {
                ForEach($lines) { $line in
                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Menu {
                                Picker("Satz", selection: Binding { line.rate } set: { line.rate = $0; line.entry = nil }) {
                                    ForEach(Self.rates.contains(line.rate) ? Self.rates : Self.rates + [line.rate], id: \.self) { Text(Self.label($0)).tag($0) }
                                }
                            } label: {
                                ChoiceLabel(text: Self.label(line.rate), isEditable: true)
                            }
                            Spacer()
                            TextField("Brutto", text: Binding { line.gross } set: { if $0 != line.gross { line.gross = $0; line.entry = nil } })
                                .keyboardType(.decimalPad)
                                .multilineTextAlignment(.trailing)
                                .monospacedDigit()
                                .foregroundStyle(.tint)
                        }
                        if let entry = entry(line) {
                            Text("Netto \(entry.net), Steuer \(entry.tax)").font(.subheadline).foregroundStyle(.secondary).monospacedDigit()
                        }
                    }
                    .padding(.vertical, 4)
                }
                .onDelete { lines.remove(atOffsets: $0) }
                Button("Satz hinzufügen") { lines.append(Line(rate: Self.rates.first { r in !lines.contains { $0.rate == r } } ?? 1900, gross: "")) }
                    .foregroundStyle(.tint)
            }
            .listStyle(.plain)
            .navigationTitle("Steuer")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern", systemImage: "checkmark", role: .confirm) {
                        if store.attempt({ try store.core.editTaxes(receipt: receipt.id, taxes: entries.compactMap(\.self)) }) { dismiss() }
                    }
                    .disabled(entries.contains { $0 == nil })
                }
            }
        }
        .calmSheet([.medium, .large])
    }

    private static func label(_ rate: UInt32) -> String {
        (Double(rate) / 10_000).formatted(.percent.precision(.fractionLength(0...2)).locale(Locale(identifier: "de_DE")))
    }
}
