import Foundation
import GroschenCore
import Observation
import SwiftUI

enum Period: CaseIterable, Identifiable {
    case thisMonth, lastMonth, thisYear, lastYear

    var id: Self { self }

    var label: String {
        switch self {
        case .thisMonth: "Dieser Monat"
        case .lastMonth: "Letzter Monat"
        case .thisYear: "Dieses Jahr"
        case .lastYear: "Letztes Jahr"
        }
    }

    /// First and last day as the core wants them.
    func days(today: Date = .now, calendar: Calendar = .current) -> (from: String, until: String)? {
        let unit: Calendar.Component = self == .thisMonth || self == .lastMonth ? .month : .year
        let back = self == .thisMonth || self == .thisYear ? 0 : -1
        guard let day = calendar.date(byAdding: unit, value: back, to: today), let span = calendar.dateInterval(of: unit, for: day),
              let last = calendar.date(byAdding: .day, value: -1, to: span.end) else { return nil }
        return (span.start.isoDay, last.isoDay)
    }
}

extension Date {
    /// "2027-01-13" in the time zone of this iPhone.
    nonisolated var isoDay: String {
        let c = Calendar(identifier: .gregorian).dateComponents([.year, .month, .day], from: self)
        return String(format: "%04d-%02d-%02d", c.year ?? 0, c.month ?? 0, c.day ?? 0)
    }

    nonisolated init?(isoDay: String) {
        let p = isoDay.split(separator: "-").compactMap { Int($0) }
        guard p.count == 3, let d = Calendar(identifier: .gregorian).date(from: DateComponents(year: p[0], month: p[1], day: p[2], hour: 12)) else { return nil }
        self = d
    }
}

extension Date {
    /// "2027-01-13T07:30" as the clock on the wall shows it.
    nonisolated var isoTime: String {
        let c = Calendar(identifier: .gregorian).dateComponents([.hour, .minute], from: self)
        return isoDay + String(format: "T%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }

    nonisolated init?(isoTime: String) {
        let parts = isoTime.split(separator: "T"), time = (parts.last ?? "").split(separator: ":").compactMap { Int($0) }
        guard parts.count == 2, time.count == 2, let day = Date(isoDay: String(parts[0])),
              let d = Calendar(identifier: .gregorian).date(bySettingHour: time[0], minute: time[1], second: 0, of: day) else { return nil }
        self = d
    }
}

@Observable
final class Filters {
    var search = ""
    var status: Status?
    var category: String?
    var trip: String?
    var period: Period?

    var isEmpty: Bool { search.isEmpty && status == nil && category == nil && trip == nil && period == nil }

    var query: Query {
        let days = period?.days()
        return Query(search: search, status: status, category: category, trip: trip, project: nil, from: days?.from, until: days?.until, attention: false)
    }

    /// Everything but the words.
    var chosen: [AnyHashable?] { [status, category, trip, period] }

    func clear() {
        (search, status, category, trip, period) = ("", nil, nil, nil, nil)
    }
}

/// One line of filters, words only. What is set is filled.
struct FilterBar: View {
    @Environment(Store.self) private var store
    @Bindable var filters: Filters

    private static let states: [(Status, String)] = [(.open, "Offen"), (.question, "Rückfrage"), (.checked, "Geprüft"), (.refunded, "Erstattet"), (.rejected, "Abgelehnt")]

    var body: some View {
        let choices = store.choices
        ScrollViewReader { row in
            ScrollView(.horizontal) {
                HStack(spacing: 8) {
                    FilterChip(title: "Status", value: $filters.status, options: Self.states).id("Status")
                    FilterChip(title: "Zeitraum", value: $filters.period, options: Period.allCases.map { ($0, $0.label) }).id("Zeitraum")
                    FilterChip(title: "Kategorie", value: $filters.category, options: choices.categories.map { ($0.id, $0.name) }).id("Kategorie")
                    if !choices.trips.isEmpty {
                        FilterChip(title: "Reise", value: $filters.trip, options: choices.trips.map { ($0.id, $0.name) }).id("Reise")
                    }
                }
            }
            .contentMargins(.horizontal, Metrics.margin, for: .scrollContent)
            .scrollIndicators(.hidden)
            .scrollClipDisabled()
            // a chosen name is longer than that of the filter
            .onChange(of: filters.period) { _, now in if now != nil { show("Zeitraum", in: row) } }
            .onChange(of: filters.category) { _, now in if now != nil { show("Kategorie", in: row) } }
            .onChange(of: filters.trip) { _, now in if now != nil { show("Reise", in: row) } }
        }
    }

    private func show(_ chip: String, in row: ScrollViewProxy) {
        // once it has its new width
        Task { withAnimation { row.scrollTo(chip) } }
    }
}

private struct FilterChip<Value: Hashable>: View {
    let title: String
    @Binding var value: Value?
    let options: [(Value, String)]

    var body: some View {
        let chosen = options.first { $0.0 == value }?.1
        Menu {
            Picker(title, selection: $value) {
                Text("Alle").tag(Value?.none)
                ForEach(options, id: \.0) { Text($0.1).tag(Value?.some($0.0)) }
            }
        } label: {
            Text(chosen ?? title)
                .font(.text(.subheadline, .semibold))
                .foregroundStyle(chosen == nil ? Color.ink : .onAction)
                .padding(.horizontal, 14)
                .frame(minHeight: 36)
                .background(chosen == nil ? Color.tile : .action, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                // 44 points to hit, without moving the chips apart
                .padding(.vertical, 4)
                .contentShape(.rect)
        }
        .menuOrder(.fixed)
        .accessibilityLabel(title)
        .accessibilityValue(chosen ?? "Alle")
    }
}
