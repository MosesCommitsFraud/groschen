import GroschenCore
import SwiftUI

/// The start of the app: the till with what is still open, and below it what was spent, by month.
struct OverviewScreen: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(Navigator.self) private var navigator
    @State private var filters = Filters()
    /// Stays while another page is open, so that nothing falls twice.
    @State private var heap = Heap()

    var body: some View {
        let overview = store.overview(filters.query), all = filters.isEmpty ? overview : store.overview(.all())
        GeometryReader { page in
            List {
                Group {
                    Till(total: overview.total, home: store.home, heap: heap, rows: all.months.flatMap(\.rows), bar: page.safeAreaInsets.top, open: open)
                    if overview.any {
                        FilterBar(filters: filters).listRowInsets(EdgeInsets(top: 12, leading: 0, bottom: 0, trailing: 0))
                    }
                    ForEach(store.home.failures, id: \.id) { FailureRow(failure: $0) }
                    if store.importer.count > 0 { ImportRow(count: store.importer.count) }
                    ForEach(overview.months, id: \.key) { MonthRows(month: $0, open: open) }
                    if overview.months.isEmpty { EmptyOverview(any: overview.any) { filters.clear() } }
                }
                .listRowSeparator(.hidden)
                .listRowBackground(Color.clear)
            }
            .listStyle(.plain)
            .scrollContentBackground(.hidden)
            .environment(\.defaultMinListRowHeight, 0)
            .scrollDismissesKeyboard(.immediately)
            .refreshable { await store.sync() }
            .reachesUp(.brand, bar: .dark, height: Till.height)
        }
        .background(Color.paper.ignoresSafeArea())
        .navigationTitle("Ausgaben")
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                NavigationLink(value: Route.trips) { Label("Reisen", glyph: .suitcase) }
                    // how many of them an admin has a question about
                    .badge(store.trips.count { $0.status == .question })
            }
            ToolbarItem(placement: .topBarTrailing) {
                NavigationLink(value: Route.settings) { Label("Einstellungen", glyph: .gear) }
            }
        }
        .safeAreaBar(edge: .bottom) {
            if capture.dictation.isActive { DictationBar(dictation: capture.dictation) } else { SearchBar(search: $filters.search) }
        }
        .overlay(alignment: .bottomTrailing) {
            if !capture.dictation.isActive { CaptureMenu() }
        }
    }

    /// What nobody has filled in yet opens where one does that.
    private func open(_ id: String) {
        Keyboard.close()
        if store.receipt(id).map({ $0.toFill && $0.status == .open }) == true { capture.entry = .fill(id) } else { navigator.path.append(.receipt(id)) }
    }
}

/// The sum on the green of the icon, and below it the coins: one for each receipt the money has not come back for.
private struct Till: View {
    let total: Total
    let home: Home
    let heap: Heap
    let rows: [ReceiptRow]
    /// The height of the bar above.
    let bar: CGFloat
    let open: (String) -> Void
    /// For a while, not only while the app starts or the iPhone changes from one network to another.
    @State private var isOffline = false

    /// Below the bar.
    static let height: CGFloat = 268

    /// Only what is not as usual.
    private var state: String? {
        let waiting = home.unsent == 1 ? "1 Änderung nicht gesendet" : "\(home.unsent) Änderungen nicht gesendet"
        switch (!isOffline, home.unsent) {
        case (true, _): return nil
        case (false, 0): return "Keine Verbindung"
        case (false, _): return "Keine Verbindung, \(waiting)"
        }
    }

    private var coins: [Heap.Thing] {
        rows.filter { $0.status != .refunded && ($0.status != .checked || $0.refundable) }
            .map { Heap.Thing(id: $0.id, glyph: .category($0.category), state: $0.coin, cents: $0.cents) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(total.euro)
                .font(.wide(44))
                .lineLimit(1)
                .minimumScaleFactor(0.5)
                .contentTransition(.numericText())
                .animation(.snappy, value: total.euro)
            if !total.open.isEmpty { Text("\(total.open) noch offen").foregroundStyle(.mint).monospacedDigit() }
            if let state { Label(state, glyph: .offline) }
        }
        .foregroundStyle(.cream)
        .accessibilityElement(children: .combine)
        .padding(.horizontal, Metrics.margin)
        .padding(.top, bar + 4)
        .frame(maxWidth: .infinity, minHeight: bar + Self.height, alignment: .topLeading)
        .background { HeapView(heap: heap, things: coins, free: 0.5, open: open) }
        .background(Color.brand)
        .clipShape(.block)
        .task(id: home.online || home.demo) {
            if home.online || home.demo {
                isOffline = false
            } else if (try? await Task.sleep(for: .seconds(6))) != nil {
                isOffline = true
            }
        }
        .listRowInsets(EdgeInsets())
    }
}

/// What was just taken or shared, until its pages are ready.
private struct ImportRow: View {
    let count: Int

    var body: some View {
        HStack(spacing: 10) {
            ProgressView()
            Text(count == 1 ? "Beleg wird übernommen" : "\(count) Belege werden übernommen").foregroundStyle(.secondary)
        }
        .font(.subheadline)
        .accessibilityElement(children: .combine)
        .listRowInsets(EdgeInsets(top: 14, leading: Metrics.margin, bottom: 2, trailing: Metrics.margin))
    }
}

/// Something the server did not accept; the change is gone.
private struct FailureRow: View {
    @Environment(Store.self) private var store
    let failure: FailureInfo

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                Text(failure.title.isEmpty ? "Nicht übernommen" : "„\(failure.title)“ nicht übernommen").fontWeight(.medium)
                Text(failure.text)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button("Verstanden") { store.core.dismiss(failure: failure.id) }
                .buttonStyle(.word)
        }
        .font(.subheadline)
        .padding(14)
        .foregroundStyle(Color.onYellow)
        .tint(.onYellow)
        .background(Color.yellow, in: .rect(cornerRadius: Metrics.key, style: .continuous))
        .listRowInsets(EdgeInsets(top: 8, leading: Metrics.edge, bottom: 4, trailing: Metrics.edge))
    }
}

private struct MonthRows: View {
    @Environment(Store.self) private var store
    let month: Month
    let open: (String) -> Void

    var body: some View {
        Beside {
            Text(month.name).frame(maxWidth: .infinity, alignment: .leading)
            Text(month.total.euro).font(.wide(.subheadline, weight: .semibold)).foregroundStyle(.muted)
        }
        .font(.wide(.title3))
        .foregroundStyle(.ink)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
        .listRowInsets(EdgeInsets(top: 22, leading: Metrics.margin, bottom: 6, trailing: Metrics.margin))
        ForEach(month.rows, id: \.id) { row in
            Button { open(row.id) } label: { ReceiptRowView(row: row) }
                .buttonStyle(.pressed)
                .listRowInsets(EdgeInsets(top: 9, leading: Metrics.margin, bottom: 9, trailing: Metrics.margin))
                .swipeActions(edge: .trailing) {
                    if row.status != .checked && row.status != .refunded {
                        Button("Löschen", glyph: .trash, role: .destructive) { _ = store.delete(row.id) }
                    }
                }
        }
    }
}

struct ReceiptRowView: View {
    @Environment(\.dynamicTypeSize) private var size
    let row: ReceiptRow

    /// The coin says it already, the word says it exactly. An open receipt needs none.
    private var word: String {
        switch row.coin {
        case .needed: row.status == .question ? row.statusLabel : row.toFill ? "Ausfüllen" : "Bitte prüfen"
        case .reading: row.problem.isEmpty ? row.statusLabel : "Noch nicht gelesen"
        case .open: row.unsent ? "Nicht gesendet" : ""
        case .checked, .refunded: row.statusLabel
        }
    }

    var body: some View {
        // large type: the amount gets a line of its own
        let isLarge = size.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .center, spacing: 12))
        HStack(alignment: isLarge ? .top : .center, spacing: 10) {
            Coin(glyph: .category(row.category), state: row.coin, isInColumn: true)
            layout {
                VStack(alignment: .leading, spacing: 2) {
                    Text(row.title).fontWeight(.semibold).lineLimit(isLarge ? 4 : 1)
                    Text([row.day, row.merchant].filter { !$0.isEmpty }.joined(separator: "  "))
                        .font(.subheadline)
                        .foregroundStyle(.muted)
                        .lineLimit(isLarge ? 2 : 1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                VStack(alignment: isLarge ? .leading : .trailing, spacing: 2) {
                    if !row.amount.isEmpty { Text(row.euro.isEmpty ? row.amount : row.euro).font(.wide(.subheadline)) }
                    if !word.isEmpty {
                        Text(word).font(.subheadline.weight(row.coin == .needed ? .semibold : .regular)).foregroundStyle(row.coin == .needed ? Color.ink : .muted)
                    } else if !row.euro.isEmpty {
                        Text(row.amount).font(.subheadline).foregroundStyle(.muted).monospacedDigit()
                    }
                }
                .layoutPriority(1)
            }
        }
        .foregroundStyle(.ink)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
        .accessibilityValue(word.isEmpty ? row.coin.word : "")
    }
}

private struct EmptyOverview: View {
    let any: Bool
    let clear: () -> Void

    var body: some View {
        VStack(spacing: 14) {
            Text(any ? "Dazu gibt es keinen Beleg." : "Noch keine Ausgaben.").foregroundStyle(.muted)
            if any {
                Button("Filter entfernen", action: clear).buttonStyle(.borderless).fontWeight(.semibold)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 60)
    }
}
