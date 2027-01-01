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
                .listRowSeparator(trip.id == trips.first?.id ? .hidden : .automatic, edges: .top)
                .alignmentGuide(.listRowSeparatorTrailing) { $0.width }
                .swipeActions(edge: .trailing) {
                    if trip.status != .checked && trip.status != .refunded {
                        Button("Löschen", systemImage: "trash", role: .destructive) { _ = store.delete(trip: trip.id) }
                    }
                }
        }
        .listStyle(.plain)
        .overlay {
            if trips.isEmpty { Text("Noch keine Reisen.").foregroundStyle(.secondary) }
        }
        .refreshable { await store.sync() }
        .navigationTitle("Reisen")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) { Button("Neue Reise", systemImage: "plus") { adds = true } }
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

    private var state: (String, Color)? {
        if trip.unsent { return ("Nicht gesendet", .secondary) }
        return switch trip.status {
        case .question: ("Rückfrage", .attention)
        case .checked, .refunded: (trip.statusLabel, .secondary)
        case .open, .reading: nil
        }
    }

    var body: some View {
        let isLarge = size.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 16))
        layout {
            VStack(alignment: .leading, spacing: 3) {
                Text(trip.title).lineLimit(isLarge ? 4 : 2)
                Text(trip.period).font(.subheadline).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: isLarge ? .leading : .trailing, spacing: 3) {
                Text(trip.refund).monospacedDigit()
                if let state { Text(state.0).font(.subheadline).foregroundStyle(state.1) }
            }
            .layoutPriority(1)
        }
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
                    TripForm(trip: trip) { new in
                        store.attempt {
                            _ = try store.core.lookAtTrip(draft: new)
                            draft = new
                        }
                    } notes: {
                    }
                    .padding(.bottom, 24)
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle("Neue Reise")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) { Button("Anlegen", systemImage: "checkmark", action: add) }
            }
        }
    }

    private func add() {
        // takes over the field that still has the keyboard
        Keyboard.close()
        Task {
            guard !draft.title.isBlank || !draft.place.isBlank else {
                store.failure = "Die Reise braucht einen Namen oder einen Ort."
                return
            }
            guard store.attempt({ try store.core.putTrip(draft: draft) }) else { return }
            dismiss()
            navigator.path.append(.trip(draft.id))
        }
    }
}
