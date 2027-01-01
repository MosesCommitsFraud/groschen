import GroschenCore
import SwiftUI

/// The start of the app: what was spent, by month.
struct OverviewScreen: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @State private var filters = Filters()

    var body: some View {
        let overview = store.overview(filters.query)
        List {
            Group {
                OverviewHead(total: overview.total, home: store.home)
                if overview.any {
                    FilterBar(filters: filters).listRowInsets(EdgeInsets())
                }
                ForEach(store.home.failures, id: \.id) { FailureRow(failure: $0) }
                if store.importer.count > 0 { ImportRow(count: store.importer.count) }
            }
            .listRowSeparator(.hidden)
            ForEach(overview.months, id: \.key) { MonthRows(month: $0) }
            if overview.months.isEmpty {
                EmptyOverview(any: overview.any) { filters.clear() }
                    .listRowSeparator(.hidden)
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 0)
        .scrollDismissesKeyboard(.immediately)
        .refreshable { await store.sync() }
        .navigationTitle("Ausgaben")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) {
                NavigationLink(value: Route.trips) { Label("Reisen", systemImage: "suitcase") }
                    // how many of them an admin has a question about
                    .badge(store.trips.count { $0.status == .question })
            }
            ToolbarItem(placement: .topBarTrailing) {
                NavigationLink(value: Route.settings) { Label("Einstellungen", systemImage: "gearshape") }
            }
        }
        .safeAreaBar(edge: .bottom) {
            if capture.dictation.isActive { DictationBar(dictation: capture.dictation) } else { SearchBar(search: $filters.search) }
        }
        .overlay(alignment: .bottomTrailing) {
            if !capture.dictation.isActive { CaptureMenu() }
        }
    }
}

private struct OverviewHead: View {
    let total: Total
    let home: Home
    @ScaledMetric(relativeTo: .largeTitle) private var size = 42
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
        VStack(alignment: .leading, spacing: 2) {
            Text(total.euro)
                .font(.system(size: size, weight: .semibold))
                .monospacedDigit()
                .contentTransition(.numericText())
                .animation(.snappy, value: total.euro)
            if !total.open.isEmpty {
                Text("\(total.open) noch offen").foregroundStyle(.secondary).monospacedDigit()
            }
            if let state {
                Text(state).foregroundStyle(.attention)
            }
        }
        .font(.subheadline)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
        .task(id: home.online || home.demo) {
            if home.online || home.demo {
                isOffline = false
            } else if (try? await Task.sleep(for: .seconds(6))) != nil {
                isOffline = true
            }
        }
        .listRowInsets(EdgeInsets(top: 0, leading: Metrics.margin, bottom: 10, trailing: Metrics.margin))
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
                Text(failure.text).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            Button("Verstanden") { store.core.dismiss(failure: failure.id) }
                .buttonStyle(.word)
        }
        .font(.subheadline)
        .padding(14)
        .background(Color.fill, in: .rect(cornerRadius: 16))
        .listRowInsets(EdgeInsets(top: 8, leading: Metrics.margin, bottom: 4, trailing: Metrics.margin))
    }
}

private struct MonthRows: View {
    @Environment(Store.self) private var store
    let month: Month

    var body: some View {
        Section {
            Beside {
                Text(month.name).frame(maxWidth: .infinity, alignment: .leading)
                Text(month.total.euro).monospacedDigit()
            }
            .font(.headline)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            .listRowInsets(EdgeInsets(top: 22, leading: Metrics.margin, bottom: 8, trailing: Metrics.margin))
            .listRowSeparator(.hidden, edges: .top)
            .alignmentGuide(.listRowSeparatorTrailing) { $0.width }
            ForEach(month.rows, id: \.id) { row in
                NavigationLink(value: Route.receipt(row.id)) { ReceiptRowView(row: row) }
                    .navigationLinkIndicatorVisibility(.hidden)
                    .listRowInsets(EdgeInsets(top: 11, leading: Metrics.margin, bottom: 11, trailing: Metrics.margin))
                    .alignmentGuide(.listRowSeparatorTrailing) { $0.width }
                    .swipeActions(edge: .trailing) {
                        if row.status != .checked && row.status != .refunded {
                            Button("Löschen", systemImage: "trash", role: .destructive) { _ = store.delete(row.id) }
                        }
                    }
            }
        }
        .listSectionSeparator(.hidden)
    }
}

struct ReceiptRowView: View {
    @Environment(\.dynamicTypeSize) private var size
    let row: ReceiptRow

    /// What is worth knowing besides the amount; an open receipt needs no word.
    private var state: (String, Color)? {
        if row.toFill, row.status == .open { return ("Ausfüllen", .attention) }
        if row.unsent { return ("Nicht gesendet", .secondary) }
        return switch row.status {
        case .question: ("Rückfrage", .attention)
        case .reading: (row.problem.isEmpty ? "Wird gelesen" : "Noch nicht gelesen", .secondary)
        case .open: row.attention ? ("Bitte prüfen", .attention) : nil
        case .checked, .refunded: (row.statusLabel, .secondary)
        }
    }

    var body: some View {
        // large type: the amount gets a line of its own
        let isLarge = size.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 16))
        layout {
            VStack(alignment: .leading, spacing: 3) {
                Text(row.title).lineLimit(isLarge ? 4 : 2)
                Text([row.day, row.merchant].filter { !$0.isEmpty }.joined(separator: "  "))
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .lineLimit(isLarge ? 2 : 1)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            VStack(alignment: isLarge ? .leading : .trailing, spacing: 3) {
                if !isLarge || !row.amount.isEmpty {
                    Text(row.euro.isEmpty ? row.amount : row.euro).monospacedDigit()
                }
                if let state {
                    Text(state.0).font(.subheadline).foregroundStyle(state.1)
                } else if !row.euro.isEmpty {
                    Text(row.amount).font(.subheadline).foregroundStyle(.secondary).monospacedDigit()
                }
            }
            .layoutPriority(1)
        }
        .accessibilityElement(children: .combine)
    }
}

private struct EmptyOverview: View {
    let any: Bool
    let clear: () -> Void

    var body: some View {
        VStack(spacing: 14) {
            Text(any ? "Dazu gibt es keinen Beleg." : "Noch keine Ausgaben.").foregroundStyle(.secondary)
            if any {
                Button("Filter entfernen", action: clear).buttonStyle(.borderless).fontWeight(.medium)
            }
        }
        .frame(maxWidth: .infinity)
        .padding(.top, 60)
    }
}
