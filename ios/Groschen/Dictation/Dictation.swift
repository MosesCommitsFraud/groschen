import AVFAudio
import GroschenCore
import Observation

/// One recording at a time. While it runs, the server turns what was said so far into text again and again, so the words
/// appear as they are spoken; after the end they stay in the field and can be changed.
@Observable
final class Dictation {
    enum Phase: Equatable {
        case idle, starting, recording
        /// The last time over the whole recording.
        case finishing
        case editing
    }

    /// Longer ones take too long and are hard to correct.
    static let limit: TimeInterval = 300
    /// As many as there is room for.
    static let bars = 44

    private(set) var phase = Phase.idle
    var text = ""
    /// What went wrong. The recording is still there if it can be tried again.
    private(set) var problem: String?
    private(set) var canRetry = false
    /// How loud it was, 0 to 1, the latest last.
    private(set) var levels = [Float](repeating: 0, count: bars)
    private(set) var seconds = 0

    @ObservationIgnored private var recording: Recording?
    @ObservationIgnored private var meter: Task<Void, Never>?
    @ObservationIgnored private var writer: Task<Void, Never>?
    @ObservationIgnored private var attempt = 0
    /// Turns a recording into text.
    @ObservationIgnored var transcribe: (Data) async throws -> String = { _ in "" }

    var isActive: Bool { phase != .idle }

    func start() async {
        guard phase == .idle else { return }
        attempt += 1
        let mine = attempt
        (text, problem, canRetry, seconds) = ("", nil, false, 0)
        levels = .init(repeating: 0, count: Self.bars)
        phase = .starting
        guard await AVAudioApplication.requestRecordPermission() else {
            guard mine == attempt else { return }
            // it can still be typed
            (problem, phase) = ("Groschen darf das Mikrofon nicht benutzen.", .editing)
            return
        }
        do {
            let recording = try await Microphone.shared.open()
            // given up in the meantime
            guard mine == attempt else { return await Microphone.shared.close(recording) }
            self.recording = recording
            phase = .recording
            meter = Task { await measure() }
            writer = Task { await write() }
        } catch {
            guard mine == attempt else { return }
            (problem, phase) = ("Die Aufnahme lässt sich nicht starten: \(error.localizedDescription)", .editing)
        }
    }

    private func measure() async {
        while phase == .recording, let recording {
            levels = levels.dropFirst() + [recording.level]
            seconds = Int(recording.seconds)
            if recording.seconds >= Self.limit { return await stop() }
            // headphones came or went
            if !recording.isRunning, (try? recording.start()) == nil { return await stop() }
            guard (try? await Task.sleep(for: .milliseconds(80))) != nil else { return }
        }
    }

    /// Each time over everything that was said: a model understands a sentence better than its pieces.
    private func write() async {
        var done = 0.0
        while phase == .recording, let recording {
            guard (try? await Task.sleep(for: .seconds(1))) != nil else { return }
            let now = recording.seconds
            // longer recordings take longer, so they are sent less often
            guard now - done >= max(2, now / 20) else { continue }
            done = now
            if let words = try? await transcribe(recording.wav), phase == .recording, !words.isEmpty { text = words }
        }
    }

    /// Ends the recording, or tries again with the one that is there.
    func stop() async {
        guard phase == .recording || canRetry, let recording else { return }
        meter?.cancel()
        writer?.cancel()
        (phase, problem, canRetry) = (.finishing, nil, false)
        await Microphone.shared.close(recording)
        let mine = attempt
        do {
            let words = try await transcribe(recording.wav)
            guard mine == attempt else { return }
            if !words.isEmpty { text = words }
            if text.isEmpty { problem = "Es war nichts zu verstehen." }
            self.recording = nil
        } catch {
            guard mine == attempt else { return }
            (problem, canRetry) = (message(of: error), true)
        }
        phase = .editing
    }

    func close() {
        attempt += 1
        meter?.cancel()
        writer?.cancel()
        if let recording { Task { await Microphone.shared.close(recording) } }
        recording = nil
        phase = .idle
    }
}
