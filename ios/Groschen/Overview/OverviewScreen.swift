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
            SwiftUI.Group {
                OverviewHead(total: overview.total, home: store.home)
                if overview.any {
                    FilterBar(filters: filters).listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 0, trailing: 0))
                }
                ForEach(store.home.failures, id: \.id) { FailureRow(failure: $0) }
                if store.importer.count > 0 { ImportRow(count: store.importer.count) }
            }
            .listRowSeparator(.hidden)
            .listRowBackground(Color.clear)
            ForEach(overview.months, id: \.key) { MonthRows(month: $0) }
            if overview.months.isEmpty {
                EmptyOverview(any: overview.any) { filters.clear() }
                    .listRowSeparator(.hidden)
                    .listRowBackground(Color.clear)
            }
        }
        .listStyle(.insetGrouped)
        .listSectionSpacing(0)
        .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
        .scrollContentBackground(.hidden)
        .onPaper()
        .environment(\.defaultMinListRowHeight, 0)
        .scrollDismissesKeyboard(.immediately)
        .refreshable { await store.sync() }
        .animation(.snappy, value: overview.months.map(\.key))
        .navigationTitle("Ausgaben")
        .navigationBarTitleDisplayMode(.inline)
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
}

/// The sum, on the green of the icon: what was spent, what is still to come back, and how far the receipts are.
private struct OverviewHead: View {
    let total: Total
    let home: Home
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
        VStack(alignment: .leading, spacing: 18) {
            VStack(alignment: .leading, spacing: 4) {
                Text(total.euro)
                    .font(.money(40))
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                    .contentTransition(.numericText())
                    .animation(.snappy, value: total.euro)
                if !total.open.isEmpty {
                    Text("\(total.open) noch offen").foregroundStyle(.creamMuted).monospacedDigit()
                }
                if let state {
                    Label(state, glyph: .offline).foregroundStyle(.cream)
                }
            }
            .accessibilityElement(children: .combine)
            if total.count > 0 { StepsRow(steps: total.steps) }
        }
        .font(.subheadline)
        .foregroundStyle(.cream)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(20)
        .background(Color.brand, in: .rect(cornerRadius: Metrics.block, style: .continuous))
        .task(id: home.online || home.demo) {
            if home.online || home.demo {
                isOffline = false
            } else if (try? await Task.sleep(for: .seconds(6))) != nil {
                isOffline = true
            }
        }
        .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 8, trailing: 0))
    }
}

/// Entered, checked, refunded: how much lies at each step, with the coins that stand for it everywhere.
private struct StepsRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let steps: [Step]

    var body: some View {
        let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(alignment: .top, spacing: 12))
        layout {
            ForEach(Array(steps.enumerated()), id: \.offset) { i, step in
                VStack(alignment: .leading, spacing: 5) {
                    CoinRow(step: i + 1, isOnBrand: true)
                    Text(step.label).font(.caption).foregroundStyle(.creamMuted)
                    Text(step.euro)
                        .font(.money(.footnote))
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                        .contentTransition(.numericText())
                        .animation(.snappy, value: step.euro)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .opacity(step.count == 0 ? 0.55 : 1)
                .accessibilityElement(children: .combine)
            }
        }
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
        .listRowInsets(EdgeInsets(top: 14, leading: 8, bottom: 2, trailing: 8))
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
        .background(Color.attentionSoft, in: .rect(cornerRadius: Metrics.group, style: .continuous))
        .listRowInsets(EdgeInsets(top: 8, leading: 0, bottom: 4, trailing: 0))
    }
}

private struct MonthRows: View {
    @Environment(Store.self) private var store
    let month: Month

    var body: some View {
        Section {
            ForEach(month.rows, id: \.id) { row in
                NavigationLink(value: Route.receipt(row.id)) { ReceiptRowView(row: row) }
                    .navigationLinkIndicatorVisibility(.hidden)
                    .listRowInsets(EdgeInsets(top: 12, leading: 14, bottom: 12, trailing: 16))
                    .listRowBackground(Color.surface)
                    .alignmentGuide(.listRowSeparatorLeading) { _ in Metrics.coin + 12 }
                    .swipeActions(edge: .trailing) {
                        if row.status != .checked && row.status != .refunded {
                            Button("Löschen", glyph: .trash, role: .destructive) { _ = store.delete(row.id) }
                        }
                    }
            }
        } header: {
            Beside {
                Text(month.name).frame(maxWidth: .infinity, alignment: .leading)
                Text(month.total.euro).font(.money(.headline))
            }
            .font(.headline)
            .foregroundStyle(Color.primary)
            .textCase(nil)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            .listRowInsets(EdgeInsets(top: 22, leading: 8, bottom: 10, trailing: 8))
        }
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
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(alignment: .top, spacing: 12))
        HStack(alignment: .top, spacing: 12) {
            Coin(glyph: row.status == .reading ? .waiting : .category(row.category))
            layout {
                VStack(alignment: .leading, spacing: 3) {
                    Text(row.title).fontWeight(.medium).lineLimit(isLarge ? 4 : 2)
                    Text([row.day, row.merchant].filter { !$0.isEmpty }.joined(separator: "  "))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(isLarge ? 2 : 1)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                VStack(alignment: isLarge ? .leading : .trailing, spacing: 4) {
                    if !isLarge || !row.amount.isEmpty {
                        Text(row.euro.isEmpty ? row.amount : row.euro).font(.money(.body))
                    }
                    HStack(spacing: 7) {
                        if let state {
                            Text(state.0).foregroundStyle(state.1)
                        } else if !row.euro.isEmpty {
                            Text(row.amount).foregroundStyle(.secondary).monospacedDigit()
                        }
                        CoinRow(step: row.status.step, of: row.refundable ? 3 : 2)
                    }
                    .font(.subheadline)
                }
                .layoutPriority(1)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(row.status == .open && state == nil ? "Offen" : "")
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
