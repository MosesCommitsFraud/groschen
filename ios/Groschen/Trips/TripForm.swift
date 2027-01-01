import GroschenCore
import SwiftUI

/// Each value is changed in a step of its own.
private enum TripStep: Hashable, Identifiable {
    case title, place, start, end, rate, project, costCenter

    var id: Self { self }

    static var atLaunch: TripStep? { Launch.opens("time") ? .start : Launch.opens("place") ? .rate : nil }
}

/// Everything that can be changed about a trip. `change` returns whether it was accepted.
struct TripForm<Notes: View>: View {
    @Environment(Store.self) private var store
    let trip: TripInfo
    /// The height of the bar above the coloured block; nil = the page has none, a new trip is worth nothing yet.
    let bar: CGFloat?
    let change: (TripDraft) -> Bool
    @ViewBuilder let notes: Notes
    @State private var step = TripStep.atLaunch

    var body: some View {
        let choices = store.choices, draft = trip.draft, isOpen = !trip.closed
        let open = { (s: TripStep) in isOpen ? { step = s } : nil as (() -> Void)? }
        VStack(alignment: .leading, spacing: 0) {
            if let bar { TripHead(trip: trip, bar: bar, rename: { step = .title }) { notes } }
            VStack(alignment: .leading, spacing: 8) {
                if bar == nil { Tile(label: "Titel", text: draft.title, prompt: "Wohin oder wofür?", action: open(.title)) }
                TilePair {
                    Tile(label: "Beginn", text: Self.moment(draft.start), action: open(.start))
                    Tile(label: "Ende", text: Self.moment(draft.end), action: open(.end))
                }
                if spansOneNight || Launch.opens("night") {
                    Toggle("Ohne Übernachtung", isOn: Binding { draft.noNight } set: { without in _ = change { $0.noNight = without } })
                        .tint(.coinDone)
                        .disabled(!isOpen)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 56)
                        .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                }
                TilePair {
                    Tile(label: "Ort", text: draft.place, action: open(.place))
                    Tile(label: "Spesensatz", text: trip.rateName, action: open(.rate))
                }
                Tile(label: "Kunde oder Projekt", text: draft.project, action: open(.project))
                if !choices.costCenters.isEmpty || !draft.costCenter.isEmpty {
                    Tile(label: "Kostenstelle", text: trip.costCenterName, action: open(.costCenter))
                }
                SectionHead(text: "Verpflegung")
                Panel {
                    ForEach(trip.days, id: \.day.date) { day in
                        TripDayRow(day: day, isEditable: isOpen) { new in
                            change { draft in
                                draft.days.removeAll { $0.date == new.date }
                                draft.days.append(new)
                            }
                        }
                    }
                }
            }
            .padding(.horizontal, Metrics.edge)
            .padding(.top, 14)
        }
        .sheet(item: $step) { sheet($0) }
    }

    @ViewBuilder private func sheet(_ step: TripStep) -> some View {
        let draft = trip.draft, choices = store.choices
        switch step {
        case .title:
            TextStep(title: "Titel", value: draft.title, prompt: "Wohin oder wofür?") { text in change { $0.title = text } }
        case .place:
            TextStep(title: "Ort", value: draft.place) { text in change { $0.place = text } }
        case .start:
            MomentStep(title: "Beginn", time: draft.start) { new in
                change {
                    // moved behind its end it keeps its length
                    let length = (Date(isoTime: $0.end) ?? new).timeIntervalSince(Date(isoTime: $0.start) ?? new)
                    $0.start = new.isoTime
                    if (Date(isoTime: $0.end) ?? new) < new { $0.end = new.addingTimeInterval(length).isoTime }
                }
            }
        case .end:
            MomentStep(title: "Ende", time: draft.end) { new in change { $0.end = new.isoTime } }
        case .rate:
            PickerSheet(title: "Spesensatz", choices: store.core.places(), current: draft.rate) { id in change { $0.rate = id } }
        case .project:
            PickerSheet(title: "Kunde oder Projekt", choices: choices.projects.map { Choice(id: $0.name, name: $0.name) }, current: draft.project, allowsNew: true, none: "Keine Angabe") { name in
                change { $0.project = name }
            }
        case .costCenter:
            PickerSheet(title: "Kostenstelle", choices: choices.costCenters, current: draft.costCenter, none: "Keine Angabe") { id in change { $0.costCenter = id } }
        }
    }

    /// "13. Januar, 07:30"
    private static func moment(_ time: String) -> String {
        guard let value = Date(isoTime: time) else { return "" }
        return "\(formatDay(seconds: Int64(value.timeIntervalSince1970))), \(time.suffix(5))"
    }

    private var spansOneNight: Bool {
        guard let start = Date(isoTime: trip.draft.start), let end = Date(isoTime: trip.draft.end) else { return false }
        return Calendar.current.dateComponents([.day], from: Calendar.current.startOfDay(for: start), to: Calendar.current.startOfDay(for: end)).day == 1
    }

    private func change(_ edit: (inout TripDraft) -> Void) -> Bool {
        var draft = trip.draft
        edit(&draft)
        return draft == trip.draft || change(draft)
    }
}

private struct TripHead<Notes: View>: View {
    let trip: TripInfo
    let bar: CGFloat
    let rename: () -> Void
    @ViewBuilder let notes: Notes

    var body: some View {
        let state = CoinState(trip: trip.status)
        Block(state: state, bar: bar) {
            VStack(alignment: .leading, spacing: 14) {
                HStack(spacing: 14) {
                    Coin(glyph: .suitcase, state: state, size: 64, ground: state.ground)
                    Tappable(isEnabled: !trip.closed, action: rename) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(trip.draft.title.isEmpty ? "Wohin oder wofür?" : trip.draft.title).font(.body.weight(.semibold)).lineLimit(3)
                            Text([trip.period, state == .open ? "" : trip.statusLabel].filter { !$0.isEmpty }.joined(separator: ", ")).opacity(0.8)
                        }
                        .font(.subheadline)
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .accessibilityElement(children: .combine)
                    }
                }
                Text(trip.refund)
                    .font(.wide(46))
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                    .contentTransition(.numericText())
                    .animation(.snappy, value: trip.refund)
                    .accessibilityLabel("Du bekommst \(trip.refund)")
                notes
            }
        }
    }
}

/// A day and a time of that day.
private struct MomentStep: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    /// "2027-01-13T07:30"
    let time: String
    let save: (Date) -> Bool
    @State private var value = Date.now

    var body: some View {
        StepSheet(title: title, heights: [.large]) {
            ScrollView {
                VStack(spacing: 8) {
                    DatePicker("Tag", selection: $value, displayedComponents: .date).datePickerStyle(.graphical).labelsHidden()
                    DatePicker("Uhrzeit", selection: $value, displayedComponents: .hourAndMinute)
                        .fontWeight(.semibold)
                        .padding(.horizontal, 14)
                        .frame(minHeight: 56)
                        .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                    Button("Fertig") { if save(value) { dismiss() } }.buttonStyle(.big).padding(.top, 8)
                }
            }
            .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
        }
        .onAppear { value = Date(isoTime: time) ?? .now }
    }
}

/// One day: what it is worth, and the meals somebody else has paid for.
private struct TripDayRow: View {
    @Environment(Store.self) private var store
    let day: TripDay
    let isEditable: Bool
    let change: (DayDraft) -> Bool
    @State private var picksPlace = false

    private var provided: String {
        let meals = [(day.day.breakfast, "Frühstück"), (day.day.lunch, "Mittagessen"), (day.day.dinner, "Abendessen")].filter(\.0).map(\.1)
        return meals.isEmpty ? "" : "\(meals.formatted(.list(type: .and).locale(Locale(identifier: "de_DE")))) gestellt"
    }

    var body: some View {
        Group {
            if isEditable {
                Menu {
                    Section("Gestellt") {
                        DayToggle(label: "Frühstück", day: day.day, part: \.breakfast, change: change)
                        DayToggle(label: "Mittagessen", day: day.day, part: \.lunch, change: change)
                        DayToggle(label: "Abendessen", day: day.day, part: \.dinner, change: change)
                    }
                    if !day.isLast {
                        Section { DayToggle(label: "Nacht ohne Beleg", day: day.day, part: \.flatNight, change: change) }
                    }
                    Section {
                        Button("Anderer Ort", glyph: .place) { picksPlace = true }
                        if day.day.rate != nil {
                            Button("Ort wie die Reise") {
                                var new = day.day
                                new.rate = nil
                                _ = change(new)
                            }
                        }
                    }
                } label: {
                    DayLabel(day: day, provided: provided, isEditable: isEditable)
                }
                .menuActionDismissBehavior(.disabled)
                .menuOrder(.fixed)
                .buttonStyle(.plain)
            } else {
                DayLabel(day: day, provided: provided, isEditable: false)
            }
        }
        .padding(.horizontal, 14)
        .sheet(isPresented: $picksPlace) {
            PickerSheet(title: day.label, choices: store.core.places(), current: day.day.rate ?? "-") { id in
                var new = day.day
                new.rate = id
                return change(new)
            }
        }
    }
}

private struct DayToggle: View {
    let label: String
    let day: DayDraft
    let part: WritableKeyPath<DayDraft, Bool>
    let change: (DayDraft) -> Bool

    var body: some View {
        Toggle(label, isOn: Binding { day[keyPath: part] } set: { on in
            var new = day
            new[keyPath: part] = on
            _ = change(new)
        })
    }
}

private struct DayLabel: View {
    let day: TripDay
    let provided: String
    let isEditable: Bool

    var body: some View {
        Beside {
            VStack(alignment: .leading, spacing: 3) {
                Text(day.label).fontWeight(.semibold)
                Text([day.class, day.place].filter { !$0.isEmpty }.joined(separator: ", ")).font(.subheadline).foregroundStyle(.secondary)
                if !provided.isEmpty { Text(provided).font(.subheadline).foregroundStyle(.secondary) }
                if !day.night.isEmpty { Text("Nacht ohne Beleg \(day.night)").font(.subheadline).foregroundStyle(.secondary) }
                if !day.note.isEmpty { Text(day.note).font(.subheadline).foregroundStyle(.attention) }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Text(day.total).font(.wide(.callout))
                if isEditable {
                    Glyph.choose.image.font(.caption2.weight(.semibold)).foregroundStyle(.tertiary).accessibilityHidden(true)
                }
            }
        }
        .foregroundStyle(.ink)
        .padding(.vertical, 11)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}
