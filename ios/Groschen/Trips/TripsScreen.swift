import GroschenCore
import SwiftUI

struct TripsScreen: View {
    @Environment(Store.self) private var store
    @State private var adds = false

    var body: some View {
        let trips = store.trips
        List(trips, id: \.id) { trip in
            NavigationLink(value: Route.trip(trip.id)) { TripRowView(trip: trip) }
                .navigationLinkIndicatorVisibility(.hidden)
                .listRowInsets(EdgeInsets(top: 11, leading: Metrics.margin, bottom: 11, trailing: Metrics.margin))
                .listRowSeparator(.hidden)
                .listRowBackground(Color.clear)
                .swipeActions(edge: .trailing) {
                    if trip.status != .checked && trip.status != .refunded {
                        Button("Löschen", glyph: .trash, role: .destructive) { _ = store.delete(trip: trip.id) }
                    }
                }
        }
        .listStyle(.plain)
        .scrollContentBackground(.hidden)
        .background(Color.paper)
        .overlay {
            if trips.isEmpty { Text("Noch keine Reisen.").foregroundStyle(.secondary) }
        }
        .refreshable { await store.sync() }
        .navigationTitle("Reisen")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) { Button("Neue Reise", glyph: .plus) { adds = true } }
        }
        .sheet(isPresented: $adds) { NewTripSheet(draft: store.core.newTrip()) }
        .onAppear {
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "new") { adds = true }
            #endif
        }
    }
}

private struct TripRowView: View {
    @Environment(\.dynamicTypeSize) private var size
    let trip: TripRow

    private var word: String {
        switch trip.status {
        case .question, .checked, .refunded: trip.statusLabel
        case .open, .reading: trip.unsent ? "Nicht gesendet" : ""
        }
    }

    var body: some View {
        let isLarge = size.isAccessibilitySize, coin = CoinState(trip: trip.status)
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .center, spacing: 12))
        HStack(alignment: isLarge ? .top : .center, spacing: 10) {
            Coin(glyph: .suitcase, state: coin, isInColumn: true)
            layout {
                VStack(alignment: .leading, spacing: 2) {
                    Text(trip.title).fontWeight(.semibold).lineLimit(isLarge ? 4 : 2)
                    Text(trip.period).font(.subheadline).foregroundStyle(.muted)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                VStack(alignment: isLarge ? .leading : .trailing, spacing: 2) {
                    Text(trip.refund).font(.wide(.subheadline))
                    if !word.isEmpty { Text(word).font(.subheadline.weight(coin == .needed ? .semibold : .regular)).foregroundStyle(coin == .needed ? Color.ink : .muted) }
                }
                .layoutPriority(1)
            }
        }
        .foregroundStyle(.ink)
        .accessibilityElement(children: .combine)
    }
}

/// The same form as for a trip that exists; nothing is kept before "Anlegen".
private struct NewTripSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @Environment(Navigator.self) private var navigator
    @State var draft: TripDraft

    var body: some View {
        let looked = Result { try store.core.lookAtTrip(draft: draft) }
        NavigationStack {
            ScrollView {
                if case .success(let trip) = looked {
                    TripForm(trip: trip, bar: nil) { new in
                        store.attempt {
                            _ = try store.core.lookAtTrip(draft: new)
                            draft = new
                        }
                    } notes: {
                    }
                    .padding(.bottom, 24)
                }
            }
            .background(Color.paper)
            .navigationTitle("Neue Reise")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", glyph: .close, role: .cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Anlegen", glyph: .check, action: add) }
            }
        }
    }

    private func add() {
        guard !draft.title.isBlank || !draft.place.isBlank else {
            store.failure = "Die Reise braucht einen Namen oder einen Ort."
            return
        }
        guard store.attempt({ try store.core.putTrip(draft: draft) }) else { return }
        dismiss()
        navigator.path.append(.trip(draft.id))
    }
}
