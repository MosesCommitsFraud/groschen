import AVFAudio
import GroschenCore
import SwiftUI

/// A page for what is said, like every other step: the words large, below them how loud it is, and one button that first
/// ends the recording and then hands it in.
struct DictationSheet: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(Navigator.self) private var navigator
    @Bindable var dictation: Dictation
    @FocusState private var isWriting: Bool

    var body: some View {
        StepSheet(title: "Diktat", leave: "Verwerfen", heights: [.height(360), .large]) {
            VStack(spacing: 14) {
                ScrollView { words }
                    .defaultScrollAnchor(.bottom, for: .sizeChanges)
                    .scrollBounceBehavior(.basedOnSize)
                    .scrollDismissesKeyboard(.interactively)
                if let problem = dictation.problem {
                    Text(problem).font(.text(.subheadline)).foregroundStyle(.muted).frame(maxWidth: .infinity, alignment: .leading)
                }
                if dictation.phase != .editing { state.frame(height: 56) }
                HStack(spacing: 10) {
                    if dictation.canRetry { Button("Noch einmal") { Task { await dictation.stop() } }.buttonStyle(.big(.beside)) }
                    end
                }
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.top, 8)
            .padding(.bottom, 10)
        }
        .foregroundStyle(.ink)
        .preferredColorScheme(Appearance.scheme)
        // a slip of the finger would take the words with it
        .interactiveDismissDisabled(!dictation.text.isBlank)
        .animation(.snappy, value: dictation.phase)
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

    private var words: some View {
        let prompt = dictation.phase == .editing ? "Was war es?" : "Zum Beispiel: Taxi zum Bahnhof, 23,50 Euro"
        return TextField("", text: $dictation.text, axis: .vertical)
            .focused($isWriting)
            .disabled(dictation.phase != .editing)
            .accessibilityLabel("Diktat")
            .frame(maxWidth: .infinity, alignment: .topLeading)
            // a prompt of the field's own stays on one line and is cut off
            .background(alignment: .topLeading) {
                if dictation.text.isEmpty { Text(prompt).foregroundStyle(.muted).fixedSize(horizontal: false, vertical: true) }
            }
            .frame(minHeight: 64, alignment: .topLeading)
            .font(.figure(.title2))
            .animation(.snappy, value: dictation.text)
    }

    /// How loud it is and for how long, or that the last words are being written down.
    @ViewBuilder private var state: some View {
        if dictation.phase == .finishing {
            HStack(spacing: 12) {
                TurningCoin(size: 26)
                Text("Wird geschrieben").foregroundStyle(.muted)
            }
            .accessibilityElement(children: .combine)
        } else {
            HStack(spacing: 16) {
                LevelBars(levels: dictation.levels)
                    .accessibilityElement()
                    .accessibilityLabel("Aufnahme läuft")
                Text(Duration.seconds(dictation.seconds), format: .time(pattern: .minuteSecond))
                    .font(.figure(.body))
                    .fixedSize()
                    .foregroundStyle(.muted)
            }
        }
    }

    @ViewBuilder private var end: some View {
        if dictation.phase == .editing {
            Button(capture.receipt == nil ? "Eintragen" : "Übernehmen", action: finish).buttonStyle(.big).disabled(dictation.text.isBlank)
        } else {
            Button("Fertig") { Task { await dictation.stop() } }.buttonStyle(.big).disabled(dictation.phase != .recording)
        }
    }

    private func feedback(_ phase: Dictation.Phase) -> SensoryFeedback? {
        switch phase {
        case .recording: .start
        case .finishing: .stop
        default: nil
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

/// The latest on the right. Where nothing was said there is a dot.
private struct LevelBars: View {
    let levels: [Float]

    var body: some View {
        HStack(spacing: 0) {
            ForEach(Array(levels.enumerated()), id: \.offset) { _, level in
                Capsule()
                    .fill(level > 0.08 ? Color.ink : .coin)
                    .frame(width: 3, height: 3 + 49 * CGFloat(level))
                    .frame(maxWidth: .infinity)
            }
        }
        .animation(.linear(duration: 0.08), value: levels)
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
