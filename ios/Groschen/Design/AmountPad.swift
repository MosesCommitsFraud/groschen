import SwiftUI
import UIKit

/// An amount while it is typed on the pad: digits, and a comma with up to two places after it.
nonisolated struct AmountEntry: Equatable {
    enum Key: Hashable {
        case digit(Int), comma, erase
    }

    /// "1234,5": as typed, without points.
    private var digits = ""
    /// Of a credit note, which stays one.
    private var isNegative = false
    /// An amount that was there before goes with the first digit, as if it were selected.
    private var isOld = false

    /// From what the core gives for editing, such as "1.234,50".
    init(_ raw: String = "") {
        for c in raw {
            if let digit = c.wholeNumberValue { press(.digit(digit)) } else if c == "," { press(.comma) }
        }
        isNegative = !digits.isEmpty && (raw.hasPrefix("-") || raw.hasPrefix("\u{2212}"))
        isOld = !digits.isEmpty
    }

    var isEmpty: Bool { digits.isEmpty }
    /// For the core.
    var text: String { (isNegative ? "-" : "") + digits }

    /// Returns false for a key there is no room for.
    @discardableResult
    mutating func press(_ key: Key) -> Bool {
        if isOld, key != .erase { digits = "" }
        isOld = false
        let parts = digits.split(separator: ",", omittingEmptySubsequences: false)
        switch key {
        case .digit(let digit):
            if parts.count == 2 {
                guard parts[1].count < 2 else { return false }
            } else if digits == "0" {
                // no amount begins with two zeros
                digits = ""
            } else if digits.count >= 7 {
                return false
            }
            digits.append(String(digit))
        case .comma:
            guard parts.count < 2 else { return false }
            digits.append(digits.isEmpty ? "0," : ",")
        case .erase:
            guard !digits.isEmpty else { return false }
            digits.removeLast()
            if digits.isEmpty { isNegative = false }
        }
        return true
    }

    /// As it stands above the pad: "1.234,5", and "0" while there is nothing.
    var shown: String {
        let parts = digits.split(separator: ",", omittingEmptySubsequences: false)
        var whole = "", count = 0
        for c in (parts.first ?? "0").reversed() {
            if count > 0, count % 3 == 0 { whole.insert(".", at: whole.startIndex) }
            whole.insert(c, at: whole.startIndex)
            count += 1
        }
        if whole.isEmpty { whole = "0" }
        if isNegative { whole.insert("-", at: whole.startIndex) }
        return parts.count == 2 ? "\(whole),\(parts[1])" : whole
    }

    /// For VoiceOver, which would read the points as ends of sentences.
    var spoken: String { text.isEmpty ? "0" : text }

    /// For the size of a coin.
    var cents: Int64 { Int64(((Double(digits.replacing(",", with: ".")) ?? 0) * 100).rounded()) }
}

/// "€" where there is a sign everybody knows, otherwise the code.
nonisolated func currencySign(_ code: String) -> String {
    ["EUR": "€", "USD": "$", "GBP": "£", "JPY": "¥"][code] ?? code
}

/// The amount, as large as the page allows. It is what the page is about.
struct AmountDisplay: View {
    @Environment(\.accessibilityReduceMotion) private var isCalm
    let entry: AmountEntry
    let currency: String
    /// Counts the keys that were not taken; each one shakes the amount.
    var refusals = 0
    var size: CGFloat = 60

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Text(entry.shown)
                .contentTransition(.numericText())
            Text(currencySign(currency))
        }
        .font(.figure(size))
        .lineLimit(1)
        .minimumScaleFactor(0.35)
        .opacity(entry.isEmpty ? 0.5 : 1)
        .animation(isCalm ? nil : .snappy(duration: 0.2), value: entry)
        .modifier(Shake(count: isCalm ? 0 : refusals))
        .animation(.linear(duration: 0.3), value: refusals)
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Betrag")
        .accessibilityValue("\(entry.spoken) \(currency)")
    }
}

/// A short no with the head.
private nonisolated struct Shake: GeometryEffect {
    var count: Int
    var animatableData: CGFloat

    init(count: Int) {
        self.count = count
        animatableData = CGFloat(count)
    }

    func effectValue(size: CGSize) -> ProjectionTransform {
        ProjectionTransform(CGAffineTransform(translationX: 9 * sin(animatableData * .pi * 3), y: 0))
    }
}

/// Ten digits, the comma and the way back. Larger than the keys of the system, and part of the page.
struct Keypad: View {
    @Binding var entry: AmountEntry
    /// Goes up with every key that was not taken.
    @Binding var refusals: Int
    @State private var taps = 0
    @FocusState private var hasKeyboard: Bool

    /// Lower keys where a picture needs the room.
    var isLow = false
    var isOnTill = false

    private static let rows: [[AmountEntry.Key]] = [
        [.digit(1), .digit(2), .digit(3)], [.digit(4), .digit(5), .digit(6)], [.digit(7), .digit(8), .digit(9)], [.comma, .digit(0), .erase],
    ]

    var body: some View {
        Grid(horizontalSpacing: 4, verticalSpacing: 4) {
            ForEach(Self.rows, id: \.self) { row in
                GridRow {
                    ForEach(row, id: \.self) { key in
                        Button { press(key) } label: { KeyLabel(key: key, height: isLow ? 50 : 64) }
                            .buttonStyle(KeyStyle(isOnTill: isOnTill))
                            .buttonRepeatBehavior(key == .erase ? .enabled : .disabled)
                    }
                }
            }
        }
        // the largest type would make twelve keys taller than the screen
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .sensoryFeedback(.selection, trigger: taps)
        .sensoryFeedback(.error, trigger: refusals)
        // a keyboard that is plugged in types as well
        .focusable()
        .focused($hasKeyboard)
        .focusEffectDisabled()
        .onKeyPress(phases: [.down, .repeat]) { press in
            if let digit = press.characters.first?.wholeNumberValue, press.characters.count == 1 { self.press(.digit(digit)) }
            else if press.characters == "," || press.characters == "." { self.press(.comma) }
            else if press.key == .delete { self.press(.erase) }
            else { return .ignored }
            return .handled
        }
        .onAppear { hasKeyboard = true }
    }

    private func press(_ key: AmountEntry.Key) {
        if entry.press(key) { taps += 1 } else { refusals += 1 }
    }
}

private struct KeyLabel: View {
    let key: AmountEntry.Key
    let height: CGFloat

    var body: some View {
        Group {
            switch key {
            case .digit(let digit): Text(String(digit))
            case .comma: Text(",").accessibilityLabel("Komma")
            case .erase: Glyph.erase.image.accessibilityLabel("Löschen")
            }
        }
        .font(.figure(.title, weight: .medium))
        .frame(maxWidth: .infinity, minHeight: height)
        .contentShape(.rect)
    }
}

/// A key gives way under the finger: nothing else tells that it was hit.
private struct KeyStyle: ButtonStyle {
    let isOnTill: Bool

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(isOnTill ? Color.onTill : .ink)
            .background(configuration.isPressed ? (isOnTill ? Color.onTill.opacity(0.14) : .tile) : .clear, in: .rect(cornerRadius: Metrics.key, style: .continuous))
            .scaleEffect(configuration.isPressed ? 0.94 : 1)
            .animation(.snappy(duration: 0.12), value: configuration.isPressed)
    }
}

/// Changes one amount: the figure, the pad, one button.
struct AmountSheet: View {
    @Environment(\.dismiss) private var dismiss
    let title: String
    let currency: String
    /// Returns whether it was accepted.
    let save: (String) -> Bool
    @State private var entry: AmountEntry
    @State private var refusals = 0

    init(title: String, raw: String, currency: String, save: @escaping (String) -> Bool) {
        self.title = title
        self.currency = currency
        self.save = save
        _entry = State(initialValue: AmountEntry(raw))
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                AmountDisplay(entry: entry, currency: currency, refusals: refusals)
                    .padding(.horizontal, Metrics.margin)
                    .frame(maxHeight: .infinity)
                    .contextMenu {
                        if UIPasteboard.general.hasStrings {
                            Button("Einsetzen") { entry = AmountEntry(UIPasteboard.general.string ?? "") }
                        }
                    }
                Keypad(entry: $entry, refusals: $refusals)
                Button("Fertig") { if save(entry.text) { dismiss() } else { refusals += 1 } }
                    .buttonStyle(.big)
                    .padding(.top, 12)
                    .padding(.bottom, 8)
            }
            .padding(.horizontal, Metrics.edge)
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", glyph: .close, role: .close) { dismiss() } }
            }
        }
        .calmSheet([.height(560), .large])
    }
}
