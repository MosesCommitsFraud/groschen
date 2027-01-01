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
    /// The line whose amount is being typed.
    @State private var typed: UUID?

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
                Group {
                    ForEach($lines) { $line in
                        VStack(alignment: .leading, spacing: 8) {
                            HStack {
                                Menu {
                                    Picker("Satz", selection: Binding { line.rate } set: { line.rate = $0; line.entry = nil }) {
                                        ForEach(Self.rates.contains(line.rate) ? Self.rates : Self.rates + [line.rate], id: \.self) { Text(Self.label($0)).tag($0) }
                                    }
                                } label: {
                                    HStack(spacing: 6) {
                                        Text(Self.label(line.rate)).fontWeight(.semibold)
                                        Glyph.choose.image.font(.text(.footnote)).foregroundStyle(.muted).accessibilityHidden(true)
                                    }
                                    .frame(minHeight: 44)
                                }
                                Spacer()
                                Button { typed = line.id } label: {
                                    Text(line.gross.isEmpty ? "Brutto" : line.gross)
                                        .font(.figure(.title3))
                                        .foregroundStyle(line.gross.isEmpty ? Color.muted : .ink)
                                        .frame(minHeight: 44)
                                        .contentShape(.rect)
                                }
                                .accessibilityLabel("Brutto \(Self.label(line.rate))")
                                .accessibilityValue(line.gross)
                            }
                            if let entry = entry(line) {
                                Text("Netto \(entry.net), Steuer \(entry.tax)").font(.text(.subheadline)).foregroundStyle(.secondary).monospacedDigit()
                            }
                        }
                        .padding(.horizontal, 14)
                        .padding(.vertical, 8)
                        .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                        .listRowInsets(EdgeInsets(top: 4, leading: Metrics.edge, bottom: 4, trailing: Metrics.edge))
                    }
                    .onDelete { lines.remove(atOffsets: $0) }
                    Button("Satz hinzufügen") { lines.append(Line(rate: Self.rates.first { r in !lines.contains { $0.rate == r } } ?? 1900, gross: "")) }
                        .fontWeight(.semibold)
                        .foregroundStyle(.actionText)
                }
                .listRowSeparator(.hidden)
                .listRowBackground(Color.clear)
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .buttonStyle(.borderless)
            .navigationTitle("Steuer")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", glyph: .close, role: .cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern", glyph: .check, role: .confirm) {
                        if store.attempt({ try store.core.editTaxes(receipt: receipt.id, taxes: entries.compactMap(\.self)) }) { dismiss() }
                    }
                    .disabled(entries.contains { $0 == nil })
                }
            }
        }
        .calmSheet([.medium, .large])
        .sheet(item: Binding { lines.first { $0.id == typed } } set: { typed = $0?.id }) { line in
            AmountSheet(title: "Brutto \(Self.label(line.rate))", raw: line.gross, currency: receipt.currency) { text in
                guard let i = lines.firstIndex(where: { $0.id == line.id }) else { return false }
                if text != line.gross { (lines[i].gross, lines[i].entry) = (text, nil) }
                return true
            }
        }
    }

    private static func label(_ rate: UInt32) -> String {
        (Double(rate) / 10_000).formatted(.percent.precision(.fractionLength(0...2)).locale(Locale(identifier: "de_DE")))
    }
}
