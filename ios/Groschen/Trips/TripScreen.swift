import GroschenCore
import SwiftUI

struct TripScreen: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    let id: String

    var body: some View {
        if let trip = store.trip(id) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    TripForm(trip: trip) { new in
                        store.attempt { try store.core.putTrip(draft: new) }
                    } notes: {
                        TripNotes(trip: trip)
                    }
                    Settlement(trip: trip)
                }
                .padding(.bottom, 24)
            }
            .scrollDismissesKeyboard(.interactively)
            .defaultScrollAnchor(Launch.opens("end") ? .bottom : nil)
            .navigationTitle("Reise")
            .navigationSubtitle(trip.statusLabel)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if !trip.closed {
                    ToolbarItem(placement: .topBarTrailing) {
                        Menu("Mehr", systemImage: "ellipsis") {
                            Button("Löschen", systemImage: "trash", role: .destructive) {
                                if store.delete(trip: id) { dismiss() }
                            }
                        }
                    }
                }
            }
        } else {
            ContentUnavailableView("Diese Reise gibt es nicht mehr.", systemImage: "suitcase")
        }
    }
}

/// What the admin asks, and what is odd.
private struct TripNotes: View {
    @Environment(Store.self) private var store
    let trip: TripInfo

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if trip.status == .question {
                QuestionNote(question: trip.question) { text in store.attempt { try store.core.answerTrip(trip: trip.draft.id, text: text) } }
            } else if !trip.answer.isEmpty {
                NoteText(text: trip.question, detail: trip.answer)
            }
            ForEach(trip.hints, id: \.text) { hint in
                Label(hint.text, systemImage: "exclamationmark.circle").foregroundStyle(.attention)
            }
        }
        .font(.subheadline)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Metrics.margin)
        .padding(.bottom, 10)
    }
}

/// The receipts of the trip, and what comes out of it all.
private struct Settlement: View {
    let trip: TripInfo

    var body: some View {
        if !trip.receipts.isEmpty {
            SectionHead(text: "Belege")
            ForEach(trip.receipts, id: \.id) { row in
                NavigationLink(value: Route.receipt(row.id)) {
                    ReceiptRowView(row: row)
                        .padding(.vertical, 11)
                        .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .overlay(alignment: .bottom) { Hairline() }
                .padding(.horizontal, Metrics.margin)
            }
            SectionHead(text: "Abrechnung")
            SumRow(label: "Verpflegung", value: trip.allowance)
            if !trip.byPerson.isEmpty { SumRow(label: "Selbst bezahlt", value: trip.byPerson) }
            SumRow(label: "Du bekommst", value: trip.refund, isResult: true)
            if !trip.byCompany.isEmpty { SumRow(label: "Von der Firma bezahlt", value: trip.byCompany) }
            if trip.unknown > 0 {
                Text(trip.unknown == 1 ? "1 Beleg ohne Betrag fehlt darin." : "\(trip.unknown) Belege ohne Betrag fehlen darin.")
                    .font(.subheadline)
                    .foregroundStyle(.attention)
                    .padding(.horizontal, Metrics.margin)
                    .padding(.top, 10)
            }
        }
    }
}

struct SectionHead: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.headline)
            .padding(.horizontal, Metrics.margin)
            .padding(.top, 30)
            .padding(.bottom, 6)
            .accessibilityAddTraits(.isHeader)
    }
}

private struct SumRow: View {
    let label: String
    let value: String
    var isResult = false

    var body: some View {
        Beside {
            Text(label)
                .foregroundStyle(isResult ? AnyShapeStyle(.primary) : AnyShapeStyle(.secondary))
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(value).monospacedDigit()
        }
        .fontWeight(isResult ? .semibold : .regular)
        .padding(.vertical, 13)
        .overlay(alignment: .bottom) { Hairline() }
        .padding(.horizontal, Metrics.margin)
        .accessibilityElement(children: .combine)
    }
}
