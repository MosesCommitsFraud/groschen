import GroschenCore
import SwiftUI

/// One value: what it is on the left, what it says on the right. A tap opens the step that changes it.
struct ValueRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let label: String
    let text: String
    /// What stands there while there is no value.
    var prompt = "Hinzufügen"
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
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 20))
        let words = layout {
            Text(label).foregroundStyle(.muted)
            Text(text.isEmpty ? (action == nil ? "–" : prompt) : text)
                .fontWeight(text.isEmpty && !isNeeded ? .regular : .semibold)
                .foregroundStyle(isNeeded ? Color.actionText : text.isEmpty ? .muted : .ink)
                .lineLimit(5)
                .multilineTextAlignment(isLarge ? .leading : .trailing)
                .frame(maxWidth: .infinity, alignment: isLarge ? .leading : .trailing)
        }
        return HStack(spacing: 10) {
            words
            if action != nil { Glyph.forward.image.font(.text(.footnote)).foregroundStyle(.muted) }
        }
        .rowInset()
        .padding(.vertical, 14)
        .frame(maxWidth: .infinity, minHeight: 54, alignment: .leading)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(label)
        .accessibilityValue(text)
    }
}

/// What it is about, at the top of a page and in its middle: the coin, the name, and the amount.
struct Head<Title: View, Amount: View>: View {
    let coin: Coin
    @ViewBuilder let title: Title
    @ViewBuilder let amount: Amount

    var body: some View {
        VStack(spacing: 0) {
            coin.padding(.bottom, 14)
            title
            amount.padding(.top, 2)
        }
        .foregroundStyle(.ink)
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity)
        .padding(.horizontal, Metrics.margin - Metrics.edge)
    }
}

struct HeadAmount: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.figure(66))
            .tracking(-2.3)
            .lineLimit(1)
            .minimumScaleFactor(0.45)
            .contentTransition(.numericText())
            .animation(.snappy, value: text)
    }
}

/// How far something has come: entered, checked, refunded.
struct Steps: View {
    let state: CoinState
    /// The day of the payout, once there was one.
    var paid = ""

    private var count: Int {
        switch state {
        case .reading, .rejected: 0
        case .open, .needed: 1
        case .checked: 2
        case .refunded: 3
        }
    }

    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            ForEach(Array(["Eingetragen", "Geprüft", "Erstattet"].enumerated()), id: \.offset) { i, name in
                let isDone = i < count
                VStack(spacing: 7) {
                    Circle()
                        .fill(isDone ? Color.action : .coin)
                        .frame(width: 34, height: 34)
                        .overlay { if isDone { Glyph.check.image.font(.system(size: 16, weight: .bold)).foregroundStyle(.onAction) } }
                    Text(name)
                        .font(.text(.subheadline, isDone ? .semibold : .regular))
                        .foregroundStyle(isDone ? Color.ink : .muted)
                        .lineLimit(1)
                        .minimumScaleFactor(0.6)
                        .overlay(alignment: .bottom) {
                            if i == 2, !paid.isEmpty { Text(paid).font(.text(.footnote)).foregroundStyle(.muted).fixedSize().offset(y: 18) }
                        }
                }
                .frame(maxWidth: .infinity)
                .background {
                    // from the circle before to this one
                    if i > 0 {
                        GeometryReader { place in
                            Capsule().fill(isDone ? Color.action : .coin).frame(width: max(0, place.size.width - 48), height: 3).position(x: 0, y: 17)
                        }
                    }
                }
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Stand")
        .accessibilityValue(paid.isEmpty ? state.word : "\(state.word) am \(paid)")
        .padding(.bottom, paid.isEmpty ? 0 : 18)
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
    /// What the way out is called.
    var leave = "Abbrechen"
    let heights: Set<PresentationDetent>
    @ViewBuilder let content: Content

    var body: some View {
        NavigationStack {
            content
                .navigationTitle(title)
                .navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button(leave, glyph: .close, role: .close) { dismiss() } }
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
                    .font(.text(.title3, .semibold))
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

private struct DayChips: View {
    let day: Date?
    let pick: (Date) -> Void

    var body: some View {
        let days = (0..<2).map { Calendar.current.date(byAdding: .day, value: -$0, to: .now) ?? .now }
        HStack(spacing: 8) {
            ForEach(Array(zip(["Heute", "Gestern"], days)), id: \.0) { name, date in
                let isOn = day?.isoDay == date.isoDay
                Button { pick(date) } label: {
                    Text(name)
                        .fontWeight(.semibold)
                        .lineLimit(1)
                        .minimumScaleFactor(0.6)
                        .padding(.horizontal, 8)
                        .foregroundStyle(isOn ? .onAction : .ink)
                        .frame(maxWidth: .infinity, minHeight: 48)
                        .background(isOn ? Color.action : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                }
                .buttonStyle(.pressed)
                .accessibilityAddTraits(isOn ? .isSelected : [])
            }
        }
        .sensoryFeedback(.selection, trigger: day)
    }
}
