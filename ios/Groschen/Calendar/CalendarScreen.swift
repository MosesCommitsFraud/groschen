import GroschenCore
import SwiftUI

/// On which days money was spent: a month at a time, and below it what for. A day shows its receipts.
struct CalendarScreen: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(Navigator.self) private var navigator
    /// Any day of the month that is shown.
    @State private var month = Date.now
    @State private var day: String?
    /// Which way the last step went, for the movement.
    @State private var isForward = true

    private static let calendar = {
        var c = Calendar(identifier: .gregorian)
        c.locale = Locale(identifier: "de_DE")
        c.firstWeekday = 2
        return c
    }()

    var body: some View {
        let shown = store.calendar(month.isoDay)
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let shown {
                    head(shown)
                    MonthGrid(month: month, days: shown.days, calendar: Self.calendar, chosen: $day)
                        .id(month.isoDay.prefix(7))
                        .transition(.push(from: isForward ? .trailing : .leading))
                        .padding(.top, 14)
                    if let day { DayRows(day: shown.days.first { $0.date == day }, rows: rows(of: day)) { store.show($0, capture, navigator) } } else { Shares(month: month.isoDay, shares: shown.categories) }
                }
            }
            .padding(.horizontal, Metrics.edge)
            .padding(.bottom, 24)
        }
        .contentShape(.rect)
        .simultaneousGesture(DragGesture(minimumDistance: 40).onEnded { drag in
            guard abs(drag.translation.width) > 2 * abs(drag.translation.height), abs(drag.translation.width) > 60 else { return }
            step(drag.translation.width < 0 ? 1 : -1)
        })
        .modifier(Pull { await store.sync() })
        .background(Color.paper.ignoresSafeArea())
        .navigationTitle("Kalender")
        .toolbar(removing: .title)
        .toolbarTitleDisplayMode(.inline)
        .toolbar {
            if !isThisMonth { ToolbarItem(placement: .topBarTrailing) { Button("Heute") { go(to: .now) } } }
        }
        // another month or another day, once even if both change
        .sensoryFeedback(.selection, trigger: [String(month.isoDay.prefix(7)), day])
    }

    private var isThisMonth: Bool { Self.calendar.isDate(month, equalTo: .now, toGranularity: .month) }

    private func head(_ shown: CalendarMonth) -> some View {
        HStack(alignment: .top, spacing: 0) {
            VStack(alignment: .leading, spacing: 0) {
                Text(shown.total.euro)
                    .font(.figure(46))
                    .tracking(-1.5)
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                    .contentTransition(.numericText())
                Text(shown.name).foregroundStyle(.muted)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityElement(children: .combine)
            stepButton("Vorheriger Monat", .back, -1)
            stepButton("Nächster Monat", .forward, 1).disabled(isThisMonth).opacity(isThisMonth ? 0.3 : 1)
        }
        .foregroundStyle(.ink)
        .padding(.leading, Metrics.margin - Metrics.edge)
    }

    private func stepButton(_ name: String, _ glyph: Glyph, _ n: Int) -> some View {
        Button(name, glyph: glyph) { step(n) }
            .labelStyle(.iconOnly)
            .buttonStyle(.pressed)
            .font(.text(.title3, .semibold))
            .frame(width: 44, height: 56)
            .contentShape(.rect)
    }

    private func step(_ n: Int) {
        guard let new = Self.calendar.date(byAdding: .month, value: n, to: month), new <= .now || Self.calendar.isDate(new, equalTo: .now, toGranularity: .month) else { return }
        go(to: new)
    }

    private func go(to new: Date) {
        isForward = new > month
        withAnimation(.snappy) { (month, day) = (new, nil) }
    }

    private func rows(of day: String) -> [ReceiptRow] {
        store.overview(Query(search: "", status: nil, category: nil, trip: nil, project: nil, from: day, until: day, attention: false)).months.flatMap(\.rows)
    }
}

private struct MonthGrid: View {
    let month: Date
    let days: [CalendarDay]
    let calendar: Calendar
    @Binding var chosen: String?

    /// nil = before the first.
    private var cells: [Date?] {
        guard let span = calendar.dateInterval(of: .month, for: month), let count = calendar.range(of: .day, in: .month, for: month)?.count else { return [] }
        let empty = (calendar.component(.weekday, from: span.start) + 5) % 7
        return Array(repeating: nil, count: empty) + (0..<count).map { calendar.date(byAdding: .day, value: $0, to: span.start) }
    }

    var body: some View {
        LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 4), count: 7), spacing: 4) {
            ForEach(["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"], id: \.self) { name in
                Text(name).font(.text(.footnote, .medium)).foregroundStyle(.muted).frame(height: 24).accessibilityHidden(true)
            }
            ForEach(Array(cells.enumerated()), id: \.offset) { _, date in
                if let date {
                    let iso = date.isoDay
                    DayCell(number: calendar.component(.day, from: date), day: days.first { $0.date == iso }, isToday: calendar.isDateInToday(date), isChosen: chosen == iso) {
                        withAnimation(.snappy) { chosen = chosen == iso ? nil : iso }
                    }
                } else {
                    Color.clear.frame(height: 1).accessibilityHidden(true)
                }
            }
        }
        // seven beside each other leave no room for more
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
    }
}

private struct DayCell: View {
    let number: Int
    /// nil = nothing was spent.
    let day: CalendarDay?
    let isToday: Bool
    let isChosen: Bool
    let choose: () -> Void

    var body: some View {
        let content = VStack(spacing: 1) {
            Text("\(number)").font(.text(.subheadline, isToday ? .semibold : .regular)).foregroundStyle(isChosen ? Color.onAction : isToday ? .actionText : day == nil ? .muted : .ink)
            Text(day.map { $0.euro.isEmpty ? "?" : $0.euro } ?? " ")
                .font(.figure(15, relativeTo: .subheadline))
                .lineLimit(1)
                .minimumScaleFactor(0.55)
                .foregroundStyle(isChosen ? .onAction : .ink)
        }
        .padding(.horizontal, 3)
        .frame(maxWidth: .infinity, minHeight: 54)
        .background(isChosen ? Color.action : day == nil ? .clear : .tile, in: .rect(cornerRadius: 14, style: .continuous))
        .overlay(alignment: .topTrailing) { if day?.attention == true, !isChosen { Circle().fill(Color.action).frame(width: 7, height: 7).padding(6) } }
        .contentShape(.rect)
        if let day {
            Button(action: choose) { content }
                .buttonStyle(.pressed)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(day.name)
                .accessibilityValue(day.total.euro)
                .accessibilityAddTraits(isChosen ? [.isButton, .isSelected] : .isButton)
        } else {
            content.accessibilityHidden(true)
        }
    }
}

private struct DayRows: View {
    let day: CalendarDay?
    let rows: [ReceiptRow]
    let open: (String) -> Void

    var body: some View {
        if let day {
            SectionHead(text: day.name)
            ReceiptButtons(rows: rows, open: open)
        }
    }
}

private struct ReceiptButtons: View {
    let rows: [ReceiptRow]
    let open: (String) -> Void

    var body: some View {
        ForEach(rows, id: \.id) { row in
            Button { open(row.id) } label: { ReceiptRowView(row: row).padding(.vertical, 11) }
                .buttonStyle(.pressed)
                .padding(.horizontal, Metrics.margin - Metrics.edge)
        }
    }
}

/// What the month's money went to. Each one opens what it is made of.
private struct Shares: View {
    @Environment(\.dynamicTypeSize) private var size
    let month: String
    let shares: [Share]

    var body: some View {
        if shares.isEmpty {
            Text("In diesem Monat nichts ausgegeben.").foregroundStyle(.muted).frame(maxWidth: .infinity).padding(.top, 40)
        } else {
            SectionHead(text: "Wofür")
            ForEach(shares, id: \.id) { share in
                NavigationLink(value: Route.spent(month: month, category: share.id)) {
                    // large type: one below the other, or long words break in the middle
                    let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 6)) : AnyLayout(HStackLayout(spacing: 12))
                    layout {
                        Coin(glyph: .category(share.icon))
                        VStack(alignment: .leading, spacing: 2) {
                            Text(share.name).fontWeight(.semibold)
                            Text(share.total.count == 1 ? "1 Beleg" : "\(share.total.count) Belege").font(.text(.subheadline)).foregroundStyle(.muted)
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        Text(share.total.euro).font(.figure(.body))
                    }
                    .foregroundStyle(.ink)
                    .padding(.horizontal, Metrics.margin - Metrics.edge)
                    .padding(.vertical, 11)
                    .contentShape(.rect)
                    .accessibilityElement(children: .combine)
                }
                .buttonStyle(.pressed)
            }
        }
    }
}

/// The receipts of one category in one month.
struct SpentScreen: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(Navigator.self) private var navigator
    /// Any day of it.
    let month: String
    /// Empty: those without one.
    let category: String

    var body: some View {
        let shown = store.calendar(month)
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if let shown, let share = shown.categories.first(where: { $0.id == category }) {
                    VStack(alignment: .leading, spacing: 0) {
                        Text(share.total.euro).font(.figure(46)).tracking(-1.5).lineLimit(1).minimumScaleFactor(0.5).foregroundStyle(.ink)
                        Text("\(share.name), \(shown.name)").foregroundStyle(.muted)
                    }
                    .padding(.horizontal, Metrics.margin - Metrics.edge)
                    .padding(.bottom, 14)
                    .accessibilityElement(children: .combine)
                    ReceiptButtons(rows: rows(shown)) { store.show($0, capture, navigator) }
                } else {
                    Text("Nichts mehr da.").foregroundStyle(.muted).frame(maxWidth: .infinity).padding(.top, 40)
                }
            }
            .padding(.horizontal, Metrics.edge)
            .padding(.bottom, 24)
        }
        .background(Color.paper.ignoresSafeArea())
        .navigationTitle("Ausgaben")
        .toolbar(removing: .title)
        .toolbarTitleDisplayMode(.inline)
    }

    private func rows(_ shown: CalendarMonth) -> [ReceiptRow] {
        store.overview(Query(search: "", status: nil, category: category, trip: nil, project: nil, from: shown.days.first?.date, until: shown.days.last?.date, attention: false)).months.flatMap(\.rows)
    }
}

private extension Store {
    /// What is still to be filled in opens where that is done.
    func show(_ id: String, _ capture: Capture, _ navigator: Navigator) {
        if receipt(id).map({ $0.toFill && $0.status == .open }) == true { capture.entry = .fill(id) } else { navigator.path.append(.receipt(id)) }
    }
}
