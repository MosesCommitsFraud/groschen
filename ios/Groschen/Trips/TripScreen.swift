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
                .padding(.horizontal, Metrics.edge)
                .padding(.top, 8)
                .padding(.bottom, 24)
            }
            .scrollDismissesKeyboard(.interactively)
            .defaultScrollAnchor(Launch.opens("end") ? .bottom : nil)
            .background(Color.paper.ignoresSafeArea())
            .navigationTitle("Reise")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if trip.deletable {
                    ToolbarItem(placement: .topBarTrailing) {
                        Menu("Mehr", glyph: .more) {
                            Button("Löschen", glyph: .trash, role: .destructive) {
                                if store.delete(trip: id) { dismiss() }
                            }
                        }
                    }
                }
            }
        } else {
            NothingHere(text: "Diese Reise gibt es nicht mehr.", glyph: .suitcase)
        }
    }
}

/// What the admin asks, and what is odd.
private struct TripNotes: View {
    @Environment(Store.self) private var store
    let trip: TripInfo

    var body: some View {
        VStack(spacing: 14) {
            if trip.status == .question {
                Answer(question: trip.question) { text in store.attempt { try store.core.answerTrip(trip: trip.draft.id, text: text) } }
            } else {
                if trip.status == .rejected { Rejected(reason: trip.reason) } else { Steps(state: CoinState(trip: trip.status), paid: trip.paid) }
                if !trip.answer.isEmpty { Answered(question: trip.question, answer: trip.answer) }
            }
            ForEach(trip.hints, id: \.text) { Hint(text: $0.text, isWarning: true) }
        }
        .padding(.top, 16)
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
                    ReceiptRowView(row: row).padding(.vertical, 9)
                }
                .buttonStyle(.pressed)
                .padding(.horizontal, Metrics.margin - Metrics.edge)
            }
            SectionHead(text: "Abrechnung")
            VStack(alignment: .leading, spacing: 0) {
                SumRow(label: "Verpflegung", value: trip.allowance)
                if !trip.byPerson.isEmpty { SumRow(label: "Selbst bezahlt", value: trip.byPerson) }
                SumRow(label: "Du bekommst", value: trip.refund, isResult: true)
                if !trip.byCompany.isEmpty { SumRow(label: "Von der Firma bezahlt", value: trip.byCompany) }
            }
            if trip.unknown > 0 {
                Text(trip.unknown == 1 ? "1 Beleg ohne Betrag fehlt darin." : "\(trip.unknown) Belege ohne Betrag fehlen darin.")
                    .font(.text(.subheadline))
                    .foregroundStyle(.actionText)
                    .padding(.horizontal, Metrics.margin - Metrics.edge)
                    .padding(.top, 10)
            }
        }
    }
}

private struct SumRow: View {
    let label: String
    let value: String
    var isResult = false

    var body: some View {
        Beside {
            Text(label)
                .fontWeight(isResult ? .semibold : .regular)
                .foregroundStyle(isResult ? Color.ink : .muted)
                .frame(maxWidth: .infinity, alignment: .leading)
            Text(value).font(.figure(.body, weight: isResult ? .semibold : .regular))
        }
        .padding(.horizontal, Metrics.margin - Metrics.edge)
        .padding(.vertical, 14)
        .accessibilityElement(children: .combine)
    }
}
