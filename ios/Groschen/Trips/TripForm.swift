import GroschenCore
import SwiftUI

/// Everything that can be changed about a trip. `change` returns whether it was accepted.
struct TripForm<Notes: View>: View {
    @Environment(Store.self) private var store
    let trip: TripInfo
    let change: (TripDraft) -> Bool
    @ViewBuilder let notes: Notes

    var body: some View {
        let choices = store.choices, draft = trip.draft, isEditable = !trip.closed
        VStack(alignment: .leading, spacing: 0) {
            TripHead(trip: trip) { text in change { $0.title = text } }
            notes
            Hairline().padding(.horizontal, Metrics.margin)
            TimeRow(label: "Beginn", time: draft.start, isEditable: isEditable) { new in
                change {
                    // moved behind its end it keeps its length
                    let length = (Date(isoTime: $0.end) ?? new).timeIntervalSince(Date(isoTime: $0.start) ?? new)
                    $0.start = new.isoTime
                    if (Date(isoTime: $0.end) ?? new) < new { $0.end = new.addingTimeInterval(length).isoTime }
                }
            }
            TimeRow(label: "Ende", time: draft.end, isEditable: isEditable) { new in change { $0.end = new.isoTime } }
            if spansOneNight || Launch.opens("night") {
                FormRow(label: "Ohne Übernachtung", isEditable: isEditable) {
                    Toggle("Ohne Übernachtung", isOn: Binding { draft.noNight } set: { without in _ = change { $0.noNight = without } })
                        .labelsHidden()
                        .disabled(!isEditable)
                        // no taller than the text of the other rows
                        .padding(.vertical, -6)
                        // has no text: its middle goes to the middle of the letters
                        .alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + 6 }
                }
            }
            FormRow(label: "Ort", isEditable: isEditable) {
                InlineText(value: draft.place, prompt: isEditable ? "Ergänzen" : "–", isEditable: isEditable, alignment: .trailing) { text in change { $0.place = text } }
                    .accessibilityLabel("Ort")
            }
            FormRow(label: "Spesensatz", isEditable: isEditable) {
                PlaceButton(title: "Spesensatz", value: draft.rate, text: trip.rateName, isEditable: isEditable) { id in change { $0.rate = id } }
            }
            FormRow(label: "Kunde oder Projekt", isEditable: isEditable) {
                ProjectButton(text: draft.project, suggestions: choices.projects, isEditable: isEditable) { name in change { $0.project = name } }
            }
            if !choices.costCenters.isEmpty || !draft.costCenter.isEmpty {
                FormRow(label: "Kostenstelle", isEditable: isEditable) {
                    ChoiceMenu(label: "Kostenstelle", value: draft.costCenter, text: trip.costCenterName, choices: choices.costCenters, isEditable: isEditable) { id in
                        _ = change { $0.costCenter = id }
                    }
                }
            }
            SectionHead(text: "Verpflegung")
            ForEach(trip.days, id: \.day.date) { day in
                TripDayRow(day: day, isEditable: isEditable) { new in
                    change { draft in
                        draft.days.removeAll { $0.date == new.date }
                        draft.days.append(new)
                    }
                }
            }
        }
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

private struct TripHead: View {
    let trip: TripInfo
    let rename: (String) -> Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            InlineText(value: trip.draft.title, prompt: "Wohin oder wofür?", isEditable: !trip.closed, save: rename)
                .accessibilityLabel("Titel")
                .font(.title3.weight(.medium))
                .foregroundStyle(trip.closed ? AnyShapeStyle(.primary) : AnyShapeStyle(.tint))
            Text(trip.refund)
                .font(.largeTitle.weight(.semibold))
                .monospacedDigit()
                .contentTransition(.numericText())
                .animation(.snappy, value: trip.refund)
                .accessibilityLabel("Du bekommst \(trip.refund)")
            Text(trip.period).font(.subheadline).foregroundStyle(.secondary)
        }
        .padding(.horizontal, Metrics.margin)
        .padding(.top, 14)
        .padding(.bottom, 16)
    }
}

/// Day and time side by side; each opens its own picker below.
private struct TimeRow: View {
    private enum Part { case day, time }

    let label: String
    /// "2027-01-13T07:30"
    let time: String
    let isEditable: Bool
    let save: (Date) -> Bool
    @State private var open: Part? = Launch.opens("time") ? .time : nil

    var body: some View {
        let value = Date(isoTime: time) ?? .now
        VStack(spacing: 0) {
            FormRow(label: label, isEditable: isEditable) {
                HStack(spacing: 14) {
                    PartButton(label: "\(label), Tag", isEnabled: isEditable, text: formatDay(seconds: Int64(value.timeIntervalSince1970))) { open = open == .day ? nil : .day }
                    PartButton(label: "\(label), Uhrzeit", isEnabled: isEditable, text: String(time.suffix(5))) { open = open == .time ? nil : .time }
                }
                .monospacedDigit()
            }
            switch open {
            case .day:
                DatePicker(label, selection: Binding { value } set: { new in
                    open = nil
                    _ = save(new)
                }, displayedComponents: .date)
                .datePickerStyle(.graphical)
                .labelsHidden()
                .padding(.horizontal, Metrics.margin - 8)
                .transition(.opacity)
            case .time:
                DatePicker(label, selection: Binding { value } set: { _ = save($0) }, displayedComponents: .hourAndMinute)
                    .datePickerStyle(.wheel)
                    .labelsHidden()
                    .transition(.opacity)
            case nil:
                EmptyView()
            }
        }
        .animation(.snappy, value: open)
    }
}

private struct PartButton: View {
    let label: String
    let isEnabled: Bool
    let text: String
    let action: () -> Void

    var body: some View {
        Tappable(isEnabled: isEnabled, action: action) { Text(text) }
            .accessibilityLabel(label)
            .accessibilityValue(text)
    }
}

/// The places there are rates for: countries and some of their cities.
private struct PlaceButton: View {
    @Environment(Store.self) private var store
    let title: String
    let value: String
    let text: String
    let isEditable: Bool
    let choose: (String) -> Bool
    @State private var isOpen = Launch.opens("place")

    var body: some View {
        Tappable(isEnabled: isEditable) { isOpen = true } label: { ChoiceLabel(text: text, isEditable: isEditable) }
            .accessibilityLabel(title)
            .accessibilityValue(text)
            .sheet(isPresented: $isOpen) { PickerSheet(title: title, choices: store.core.places(), current: value, choose: choose) }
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
                        Button("Anderer Ort", systemImage: "mappin.and.ellipse") { picksPlace = true }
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
        .overlay(alignment: .bottom) { Hairline() }
        .padding(.horizontal, Metrics.margin)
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
        HStack(alignment: .firstTextBaseline, spacing: 16) {
            VStack(alignment: .leading, spacing: 3) {
                Text(day.label).foregroundStyle(.primary)
                Text([day.class, day.place].filter { !$0.isEmpty }.joined(separator: ", ")).font(.subheadline).foregroundStyle(.secondary)
                if !provided.isEmpty { Text(provided).font(.subheadline).foregroundStyle(.secondary) }
                if !day.night.isEmpty { Text("Nacht ohne Beleg \(day.night)").font(.subheadline).foregroundStyle(.secondary) }
                if !day.note.isEmpty { Text(day.note).font(.subheadline).foregroundStyle(.attention) }
            }
            .multilineTextAlignment(.leading)
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(alignment: .firstTextBaseline, spacing: 5) {
                Text(day.total).monospacedDigit()
                if isEditable {
                    Image(systemName: "chevron.up.chevron.down").font(.caption2.weight(.semibold)).foregroundStyle(.tertiary).accessibilityHidden(true)
                }
            }
            .foregroundStyle(isEditable ? AnyShapeStyle(.tint) : AnyShapeStyle(.primary))
        }
        .padding(.vertical, 11)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}
