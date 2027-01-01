import GroschenCore
import SwiftUI

/// What is still open, large. Then what waits for the person, one card each, and the rest by month.
struct OverviewScreen: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(Navigator.self) private var navigator
    @State private var filters = Filters()
    @State private var isSearching = false
    @FocusState private var isTyping: Bool

    var body: some View {
        let overview = store.overview(filters.query), needed = overview.months.flatMap(\.rows).filter { $0.coin == .needed }
        List {
            Group {
                // while somebody searches, the sum is that of what was found
                OpenTotal(total: overview.total, home: store.home, isPart: !filters.isEmpty)
                ForEach(store.home.failures, id: \.id) { FailureRow(failure: $0) }
                if store.importer.count > 0 { ImportRow(count: store.importer.count) }
                ForEach(needed, id: \.id) { row in
                    Button { open(row.id) } label: { TodoCard(row: row, receipt: store.receipt(row.id)) }
                        .buttonStyle(.pressed)
                        .listRowInsets(EdgeInsets(top: 5, leading: Metrics.edge, bottom: 5, trailing: Metrics.edge))
                        .modifier(SwipeToDelete(row: row))
                }
                ForEach(overview.months, id: \.key) { month in
                    let rest = month.rows.filter { $0.coin != .needed }
                    if !rest.isEmpty { ReceiptRows(name: month.name, rows: rest, open: open) }
                }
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
        .background(Color.paper.ignoresSafeArea())
        // for the way back; the sum says well enough what this is
        .navigationTitle("Belege")
        .toolbar(removing: .title)
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            if !isSearching {
                ToolbarItem(placement: .topBarTrailing) {
                    Button("Suchen", glyph: .search) {
                        isSearching = true
                        isTyping = true
                    }
                }
            }
        }
        .toolbarVisibility(isSearching ? .hidden : .automatic, for: .navigationBar)
        .safeAreaBar(edge: .top) {
            if isSearching { SearchBar(filters: filters, isFocused: $isTyping, close: endSearch) }
        }
        .animation(.snappy, value: isSearching)
    }

    private func endSearch() {
        isTyping = false
        isSearching = false
        filters.clear()
    }

    /// What nobody has filled in yet opens where one does that.
    private func open(_ id: String) {
        Keyboard.close()
        if store.receipt(id).map({ $0.toFill && $0.status == .open }) == true { capture.entry = .fill(id) } else { navigator.path.append(.receipt(id)) }
    }
}

/// What the person still gets, large.
private struct OpenTotal: View {
    let total: Total
    let home: Home
    /// Of what was found, not of everything.
    let isPart: Bool
    /// For a while, not only while the app starts or the iPhone changes from one network to another.
    @State private var isOffline = false

    /// Only what is not as usual.
    private var state: String? {
        let waiting = home.unsent == 1 ? "1 Änderung nicht gesendet" : "\(home.unsent) Änderungen nicht gesendet"
        switch (!isOffline, home.unsent) {
        case (true, _): return nil
        case (false, 0): return "Keine Verbindung"
        case (false, _): return "Keine Verbindung, \(waiting)"
        }
    }

    var body: some View {
        let amount = isPart || total.open.isEmpty ? total.euro : total.open
        VStack(alignment: .leading, spacing: 0) {
            Text(amount)
                .font(.figure(60))
                .tracking(-2)
                .lineLimit(1)
                .minimumScaleFactor(0.5)
                .contentTransition(.numericText())
                .animation(.snappy, value: amount)
            Text(isPart ? "gefunden" : total.open.isEmpty ? "nichts mehr offen" : "noch offen").foregroundStyle(.muted)
            if let state { Label(state, glyph: .offline).foregroundStyle(.actionText).padding(.top, 6) }
        }
        .foregroundStyle(.ink)
        .accessibilityElement(children: .combine)
        .task(id: home.online || home.demo) {
            if home.online || home.demo {
                isOffline = false
            } else if (try? await Task.sleep(for: .seconds(6))) != nil {
                isOffline = true
            }
        }
        .listRowInsets(EdgeInsets(top: 4, leading: Metrics.margin, bottom: 14, trailing: Metrics.margin))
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
        .font(.text(.subheadline))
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
        .font(.text(.subheadline))
        .padding(14)
        .background(Color.soft, in: .rect(cornerRadius: Metrics.key, style: .continuous))
        .listRowInsets(EdgeInsets(top: 8, leading: Metrics.edge, bottom: 4, trailing: Metrics.edge))
    }
}

/// What the person has to do comes first, and then for what.
private struct TodoCard: View {
    @Environment(\.dynamicTypeSize) private var size
    let row: ReceiptRow
    let receipt: ReceiptInfo?

    private var text: String {
        guard let receipt else { return row.title }
        if receipt.status == .question { return receipt.question }
        if receipt.isForHand { return "Ausfüllen" }
        if let doubt = receipt.doubts.first { return "\(doubt.label): \(doubt.doubt)" }
        return receipt.hints.first(where: \.warning)?.text ?? "Prüfen"
    }

    var body: some View {
        let isLarge = size.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout(spacing: 13))
        layout {
            Coin(glyph: .category(row.category), state: .needed)
            VStack(alignment: .leading, spacing: 1) {
                Text(text).fontWeight(.semibold).lineLimit(isLarge ? 6 : 3)
                if text != row.title { Text(row.title).font(.text(.subheadline)).foregroundStyle(.muted).lineLimit(isLarge ? 3 : 1) }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            if !row.amount.isEmpty { Text(row.euro.isEmpty ? row.amount : row.euro).font(.figure(.body)).layoutPriority(1) }
        }
        .foregroundStyle(.ink)
        .padding(.horizontal, 16)
        .padding(.vertical, 15)
        .background(Color.soft, in: .rect(cornerRadius: Metrics.panel, style: .continuous))
        .accessibilityElement(children: .combine)
        .accessibilityValue(CoinState.needed.word)
    }
}

private struct SwipeToDelete: ViewModifier {
    @Environment(Store.self) private var store
    let row: ReceiptRow

    func body(content: Content) -> some View {
        content.swipeActions(edge: .trailing) {
            if row.status != .checked && row.status != .refunded {
                Button("Löschen", glyph: .trash, role: .destructive) { _ = store.delete(row.id) }
            }
        }
    }
}

private struct ReceiptRows: View {
    let name: String
    let rows: [ReceiptRow]
    let open: (String) -> Void

    var body: some View {
        Beside {
            Text(name).font(.figure(.title2)).foregroundStyle(.ink).frame(maxWidth: .infinity, alignment: .leading)
            Text("\(rows.count)").font(.text(.title3)).foregroundStyle(.muted).monospacedDigit()
        }
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
        .listRowInsets(EdgeInsets(top: 20, leading: Metrics.margin, bottom: 4, trailing: Metrics.margin))
        ForEach(rows, id: \.id) { row in
            Button { open(row.id) } label: { ReceiptRowView(row: row) }
                .buttonStyle(.pressed)
                .listRowInsets(EdgeInsets(top: 11, leading: Metrics.margin, bottom: 11, trailing: Metrics.margin))
                .modifier(SwipeToDelete(row: row))
        }
    }
}

struct ReceiptRowView: View {
    @Environment(\.dynamicTypeSize) private var size
    let row: ReceiptRow

    /// The coin says it already, the word says it exactly. An open receipt needs none.
    private var word: String {
        switch row.coin {
        case .needed: row.status == .question ? row.statusLabel : row.toFill ? "Ausfüllen" : "Unsicher"
        case .reading: row.problem.isEmpty ? row.statusLabel : "Noch nicht gelesen"
        case .open: row.unsent ? "Nicht gesendet" : ""
        case .checked, .refunded, .rejected: row.statusLabel
        }
    }

    var body: some View {
        // large type: the amount gets a line of its own
        let isLarge = size.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .center, spacing: 12))
        // and the coin stands above, or long words break in the middle
        let outer = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout(alignment: .center, spacing: 10))
        outer {
            Coin(glyph: .category(row.category), state: row.coin, isInColumn: true)
            layout {
                VStack(alignment: .leading, spacing: 2) {
                    Text(row.title).fontWeight(.semibold).lineLimit(isLarge ? 4 : 1)
                    Text([row.day, row.merchant].filter { !$0.isEmpty }.joined(separator: "  "))
                        .font(.text(.subheadline))
                        .foregroundStyle(.muted)
                        .lineLimit(isLarge ? 2 : 1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                VStack(alignment: isLarge ? .leading : .trailing, spacing: 2) {
                    if !row.amount.isEmpty { Text(row.euro.isEmpty ? row.amount : row.euro).font(.figure(.body)) }
                    if !word.isEmpty {
                        Text(word).font(.text(.subheadline)).foregroundStyle(.muted)
                    } else if !row.euro.isEmpty {
                        Text(row.amount).font(.text(.subheadline)).foregroundStyle(.muted).monospacedDigit()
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
                Button("Filter entfernen", action: clear).buttonStyle(.word)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 60)
    }
}
