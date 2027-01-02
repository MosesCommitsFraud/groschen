import AVFAudio
import GroschenCore
import SwiftUI

/// Takes the place of the bar below while something is said: the words, and under them how to end it.
struct DictationBar: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(Navigator.self) private var navigator
    @Bindable var dictation: Dictation
    @FocusState private var typing: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let problem = dictation.problem {
                HStack(alignment: .firstTextBaseline) {
                    Text(problem).foregroundStyle(.actionText).frame(maxWidth: .infinity, alignment: .leading)
                    if dictation.canRetry {
                        Button("Noch einmal") { Task { await dictation.stop() } }.buttonStyle(.word)
                    }
                }
                .font(.text(.subheadline))
            }
            TextField(prompt, text: $dictation.text, axis: .vertical)
                .font(.text(.body))
                .lineLimit(1...8)
                .focused($typing)
                .disabled(dictation.phase != .editing)
                .frame(maxWidth: .infinity, minHeight: 28, alignment: .topLeading)
                .padding(.trailing, 12)
            HStack(spacing: 14) {
                Button("Verwerfen", glyph: .close) { dictation.close() }
                    .labelStyle(.iconOnly)
                    .font(.text(.body, .medium))
                    .foregroundStyle(.secondary)
                    .frame(width: 44, height: 44)
                    .contentShape(.circle)
                Spacer(minLength: 0)
                if dictation.phase != .editing {
                    if dictation.phase == .finishing {
                        TurningCoin(size: 24, ink: .actionText)
                    } else {
                        LevelBars(levels: dictation.levels, isOn: dictation.phase == .recording)
                    }
                    Text(Duration.seconds(dictation.seconds), format: .time(pattern: .minuteSecond))
                        .font(.text(.footnote, .medium))
                        .monospacedDigit()
                        .fixedSize()
                        .foregroundStyle(.secondary)
                    Spacer(minLength: 0)
                }
                DictationEnd(dictation: dictation, finish: finish)
            }
        }
        .buttonStyle(.plain)
        .padding(.leading, 20)
        .padding(.trailing, 8)
        .padding(.top, 18)
        .padding(.bottom, 8)
        .glassEffect(.regular.tint(Color.paper.opacity(0.5)), in: .rect(cornerRadius: 30))
        .padding(.horizontal, 12)
        .padding(.bottom, 4)
        .animation(.snappy, value: dictation.phase)
        .animation(.snappy, value: dictation.text)
        .sensoryFeedback(trigger: dictation.phase) { _, now in feedback(now) }
        .modifier(Interruptions(dictation: dictation))
        #if DEBUG
        .task {
            // launch argument for trying out without a server: -says "Taxi, 23,50 Euro"
            guard let words = UserDefaults.standard.string(forKey: "says") else { return }
            try? await Task.sleep(for: .seconds(2))
            await dictation.stop()
            dictation.text = words
        }
        #endif
    }

    private func feedback(_ phase: Dictation.Phase) -> SensoryFeedback? {
        switch phase {
        case .recording: .start
        case .finishing: .stop
        default: nil
        }
    }
    private var prompt: String {
        switch dictation.phase {
        case .editing: "Was war es?"
        case .finishing: "Wird geschrieben"
        default: "Zum Beispiel: Taxi zum Bahnhof, 23,50 Euro"
        }
    }

    private func finish() {
        let text = dictation.text.trimmingCharacters(in: .whitespacesAndNewlines)
        let isDone = store.attempt {
            if let receipt = capture.receipt {
                try store.core.say(receipt: receipt, text: text)
            } else {
                try store.core.add(id: store.core.newId(), created: Int64(Date.now.timeIntervalSince1970), files: [], spoken: text, values: [])
            }
        }
        if isDone {
            Keyboard.close()
            dictation.close()
            // that is where it can be seen
            if capture.receipt == nil { navigator.show([]) }
        }
    }
}

/// First stop, then hand in.
private struct DictationEnd: View {
    let dictation: Dictation
    let finish: () -> Void

    var body: some View {
        let isEditing = dictation.phase == .editing
        let isOff = isEditing ? dictation.text.isBlank : dictation.phase != .recording
        Button(isEditing ? "Übernehmen" : "Aufnahme beenden", glyph: isEditing ? .send : .stop) {
            if isEditing { finish() } else { Task { await dictation.stop() } }
        }
        .labelStyle(.iconOnly)
        .font(.text(.body, .semibold))
        .foregroundStyle(.onAction)
        .contentTransition(.symbolEffect(.replace))
        .dynamicTypeSize(...DynamicTypeSize.xxLarge) // the circle does not grow with it
        .frame(width: 44, height: 44)
        .background(isEditing ? AnyShapeStyle(.action) : AnyShapeStyle(.danger), in: .circle)
        .contentShape(.circle)
        .opacity(isOff ? 0.35 : 1)
        .disabled(isOff)
    }
}

private struct LevelBars: View {
    let levels: [Float]
    let isOn: Bool

    var body: some View {
        HStack(spacing: 3) {
            ForEach(Array(levels.enumerated()), id: \.offset) { _, level in
                Capsule().frame(width: 2.5, height: 3 + 23 * CGFloat(level))
            }
        }
        .frame(height: 26)
        .foregroundStyle(.actionText)
        .opacity(isOn ? 1 : 0.3)
        .accessibilityElement()
        .accessibilityLabel(isOn ? "Aufnahme läuft" : "Wird geschrieben")
    }
}

/// A call, another app: what was said until then is kept. The display stays on as long as it runs.
private struct Interruptions: ViewModifier {
    @Environment(\.scenePhase) private var scene
    let dictation: Dictation

    func body(content: Content) -> some View {
        content
            .onChange(of: scene) { _, now in
                if now == .background { Task { await dictation.stop() } }
            }
            .onReceive(NotificationCenter.default.publisher(for: AVAudioSession.interruptionNotification)) { _ in
                Task { await dictation.stop() }
            }
            .onChange(of: dictation.phase, initial: true) { _, now in UIApplication.shared.isIdleTimerDisabled = now == .recording }
            .onDisappear { UIApplication.shared.isIdleTimerDisabled = false }
    }
}
