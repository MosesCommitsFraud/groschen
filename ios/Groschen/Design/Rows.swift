import GroschenCore
import SwiftUI

/// One value: what it is on the left, what it says beside it. A tap opens the step that changes it.
struct ValueRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let label: String
    let text: String
    /// What stands there while there is no value.
    var prompt = "Leer"
    /// Somebody has to look at this one.
    var isNeeded = false
    /// nil = it cannot be changed.
    let action: (() -> Void)?

    var body: some View {
        if let action {
            Button(action: action) { content }.buttonStyle(.pressed)
        } else {
            content
        }
    }

    private var content: some View {
        let isLarge = size.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        return layout {
            Text(label).foregroundStyle(.muted).frame(width: isLarge ? nil : 118, alignment: .leading)
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                if isNeeded { Circle().fill(Color.action).frame(width: 9, height: 9).alignmentGuide(.firstTextBaseline) { $0.height } }
                Text(text.isEmpty ? (action == nil ? "–" : prompt) : text)
                    .fontWeight(text.isEmpty && !isNeeded ? .regular : .medium)
                    .foregroundStyle(text.isEmpty && !isNeeded ? Color.muted : .ink)
                    .lineLimit(5)
                    .multilineTextAlignment(.leading)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 14)
        .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(text)
    }
}

/// Lines that belong together, on one surface.
struct Panel<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Group(subviews: content) { rows in
                ForEach(rows) { row in
                    if row.id != rows.first?.id { Hairline().padding(.leading, 16) }
                    row
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.side, in: .rect(cornerRadius: Metrics.panel, style: .continuous))
    }
}

/// What it is about, at the top of a page: the coin, the name, and the amount.
struct Head<Title: View, Amount: View>: View {
    let coin: Coin
    @ViewBuilder let title: Title
    @ViewBuilder let amount: Amount

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 14) {
                coin
                title.frame(maxWidth: .infinity, alignment: .leading)
            }
            amount
        }
        .foregroundStyle(.ink)
        .padding(.horizontal, Metrics.margin - Metrics.edge)
        .padding(.bottom, 4)
    }
}

/// What waits for the person, on a breath of the one colour that says so.
struct TodoCard<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 12) { content }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(Color.soft, in: .rect(cornerRadius: Metrics.key, style: .continuous))
    }
}

/// On such a card.
struct TodoButton: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.body.weight(.semibold))
            .foregroundStyle(Color.onAction)
            .padding(.horizontal, 18)
            .frame(minHeight: 48)
            .background(Color.action, in: .rect(cornerRadius: Metrics.field, style: .continuous))
            .contentShape(.rect)
            .opacity(configuration.isPressed ? 0.7 : 1)
    }
}

/// The name of what follows.
struct SectionHead: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.figure(.title3))
            .foregroundStyle(.ink)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
            .padding(.top, 24)
            .padding(.bottom, 10)
            .frame(maxWidth: .infinity, alignment: .leading)
            .accessibilityAddTraits(.isHeader)
    }
}

/// A step in a sheet: its name, the way out, and what is to be changed.
struct StepSheet<Content: View>: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let heights: Set<PresentationDetent>
    @ViewBuilder let content: Content

    var body: some View {
        NavigationStack {
            content
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", glyph: .close, role: .close) { dismiss() } }
                }
        }
        .calmSheet(heights)
    }
}

/// A text, large, with the keyboard already there.
struct TextStep: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let value: String
    var prompt = ""
    /// Returns whether it was accepted.
    let save: (String) -> Bool
    @State private var draft = ""
    @FocusState private var isWriting: Bool

    var body: some View {
        StepSheet(title: title, heights: [.height(230), .large]) {
            VStack(spacing: 14) {
                TextField(prompt.isEmpty ? title : prompt, text: $draft, axis: .vertical)
                    .accessibilityLabel(title)
                    .font(.title3.weight(.semibold))
                    .lineLimit(1...4)
                    .focused($isWriting)
                    .submitLabel(.done)
                    .padding(16)
                    .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                    .onChange(of: draft) { _, now in
                        // in a field that grows, return would make a new line
                        guard now.contains("\n") else { return }
                        draft = now.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces)
                        finish()
                    }
                Button("Fertig", action: finish).buttonStyle(.big)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Metrics.edge)
            .padding(.top, 8)
        }
        .onAppear {
            draft = value
            isWriting = true
        }
    }

    private func finish() {
        if draft == value || save(draft) { dismiss() }
    }
}

/// The days one means most often, and a calendar for the others.
struct DateStep: View {
    @Environment(\.dismiss) private var dismiss
    var title = "Datum"
    let day: Date?
    var latest = Date.now.addingTimeInterval(86_400)
    let save: (Date) -> Bool

    var body: some View {
        StepSheet(title: title, heights: [.height(500), .large]) {
            ScrollView {
                DayChips(day: day, pick: pick)
                DatePicker(title, selection: Binding { day ?? .now } set: { pick($0) }, in: ...max(latest, day ?? .now), displayedComponents: .date)
                    .datePickerStyle(.graphical)
                    .labelsHidden()
            }
            .scrollBounceBehavior(.basedOnSize)
            .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
        }
    }

    private func pick(_ new: Date) {
        if save(new) { dismiss() }
    }
}

struct DayChips: View {
    let day: Date?
    var isOnTill = false
    /// The way to the calendar, where there is none on the same page.
    var other: (() -> Void)?
    let pick: (Date) -> Void

    var body: some View {
        let days = (0..<2).map { Calendar.current.date(byAdding: .day, value: -$0, to: .now) ?? .now }
        let isOther = day.map { chosen in !days.contains { $0.isoDay == chosen.isoDay } } ?? false
        HStack(spacing: 8) {
            ForEach(Array(zip(["Heute", "Gestern"], days)), id: \.0) { name, date in
                Chip(text: name, isOn: day?.isoDay == date.isoDay, isOnTill: isOnTill) { pick(date) }
            }
            if let other {
                Chip(text: isOther ? formatDay(seconds: Int64((day ?? .now).timeIntervalSince1970)) : "Anderer Tag", isOn: isOther, isOnTill: isOnTill, action: other)
            }
        }
        .sensoryFeedback(.selection, trigger: day)
    }
}

struct Chip: View {
    let text: String
    let isOn: Bool
    var isOnTill = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(text)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(isOnTill ? (isOn ? Color.till : .onTill) : isOn ? .onAction : .ink)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .padding(.horizontal, 12)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(isOnTill ? (isOn ? Color.tillCoin : .onTill.opacity(0.12)) : isOn ? .action : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
        }
        .buttonStyle(.pressed)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
