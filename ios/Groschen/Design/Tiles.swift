import GroschenCore
import SwiftUI

/// One value: what it is, and below it what it says. A tap opens the step that changes it.
struct Tile<Extra: View>: View {
    let label: String
    let text: String
    /// What stands there while there is no value.
    var prompt = "Leer"
    /// Somebody has to look at this one.
    var isNeeded = false
    /// nil = it cannot be changed.
    let action: (() -> Void)?
    @ViewBuilder let extra: Extra

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let action {
                Button(action: action) { content }.buttonStyle(.pressed)
            } else {
                content
            }
            extra
                .padding(.horizontal, 14)
                .padding(.bottom, 11)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .foregroundStyle(isNeeded ? Color.onYellow : .ink)
        .background(isNeeded ? Color.yellow : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
        .animation(.snappy, value: isNeeded)
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label).font(.footnote).foregroundStyle(isNeeded ? Color.onYellow.opacity(0.75) : .muted)
            Text(text.isEmpty ? (action == nil ? "–" : prompt) : text)
                .fontWeight(text.isEmpty && !isNeeded ? .regular : .semibold)
                .foregroundStyle(text.isEmpty && !isNeeded ? Color.muted : isNeeded ? .onYellow : .ink)
                .lineLimit(5)
                .multilineTextAlignment(.leading)
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(text)
    }
}

extension Tile where Extra == EmptyView {
    init(label: String, text: String, prompt: String = "Leer", isNeeded: Bool = false, action: (() -> Void)?) {
        self.init(label: label, text: text, prompt: prompt, isNeeded: isNeeded, action: action) {}
    }
}

/// Two beside each other, in large type one below the other.
struct TilePair<Content: View>: View {
    @Environment(\.dynamicTypeSize) private var size
    @ViewBuilder let content: Content

    var body: some View {
        let layout = size >= .xxxLarge ? AnyLayout(VStackLayout(spacing: 8)) : AnyLayout(HStackLayout(alignment: .top, spacing: 8))
        layout { content }.fixedSize(horizontal: false, vertical: true)
    }
}

/// Lines that belong together, on one surface.
struct Panel<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 0) { content }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.vertical, 4)
            .background(Color.tile, in: .rect(cornerRadius: Metrics.key, style: .continuous))
    }
}

/// The name of what follows.
struct SectionHead: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.wide(.headline))
            .foregroundStyle(.ink)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
            .padding(.top, 26)
            .padding(.bottom, 8)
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
    /// The way to the calendar, where there is none on the same page.
    var other: (() -> Void)?
    let pick: (Date) -> Void

    var body: some View {
        let days = (0..<2).map { Calendar.current.date(byAdding: .day, value: -$0, to: .now) ?? .now }
        let isOther = day.map { chosen in !days.contains { $0.isoDay == chosen.isoDay } } ?? false
        HStack(spacing: 8) {
            ForEach(Array(zip(["Heute", "Gestern"], days)), id: \.0) { name, date in
                Chip(text: name, isOn: day?.isoDay == date.isoDay) { pick(date) }
            }
            if let other {
                Chip(text: isOther ? formatDay(seconds: Int64((day ?? .now).timeIntervalSince1970)) : "Anderer Tag", isOn: isOther, action: other)
            }
        }
        .sensoryFeedback(.selection, trigger: day)
    }
}

struct Chip: View {
    let text: String
    let isOn: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Text(text)
                .font(.subheadline.weight(.semibold))
                .foregroundStyle(isOn ? Color.onAccent : .ink)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                .padding(.horizontal, 12)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(isOn ? Color.accentColor : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
        }
        .buttonStyle(.pressed)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}
