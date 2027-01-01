import AVFAudio
import Foundation
import Synchronization

/// What is said, in the memory only: 16 kHz, one channel, as the speech model wants it. Five minutes are 10 MB.
/// The sound arrives on a thread of its own, everything it touches lies behind the lock.
nonisolated final class Recording: @unchecked Sendable {
    static let rate = 16_000.0
    private static let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate, channels: 1, interleaved: true)!

    private struct State {
        var level: Float = 0
        var samples = Data()
        var isOpen = true
    }

    private let engine = AVAudioEngine()
    private let state = Mutex(State())

    /// 0 to 1.
    var level: Float { state.withLock(\.level) }
    var seconds: TimeInterval { Double(state.withLock { $0.samples.count }) / 2 / Self.rate }

    var isRunning: Bool {
        #if DEBUG
        if UserDefaults.standard.string(forKey: "voice") != nil { return true }
        #endif
        return engine.isRunning
    }

    /// Everything so far as a WAV file.
    var wav: Data {
        let samples = state.withLock(\.samples)
        var out = Data()
        func put(_ text: String) { out.append(contentsOf: text.utf8) }
        func put<N: FixedWidthInteger>(_ n: N) { withUnsafeBytes(of: n.littleEndian) { out.append(contentsOf: $0) } }
        put("RIFF"); put(UInt32(36 + samples.count)); put("WAVEfmt "); put(UInt32(16)); put(UInt16(1)); put(UInt16(1))
        put(UInt32(Self.rate)); put(UInt32(Self.rate * 2)); put(UInt16(2)); put(UInt16(16)); put("data"); put(UInt32(samples.count))
        out.append(samples)
        return out
    }

    /// Also goes on after headphones came or went: the engine stops then, and the microphone may sound different.
    func start() throws {
        #if DEBUG
        // launch argument for trying out without a microphone: -voice /path/to/speech.wav
        if let path = UserDefaults.standard.string(forKey: "voice") { return try play(AVAudioFile(forReading: URL(filePath: path))) }
        #endif
        let input = engine.inputNode
        input.removeTap(onBus: 0)
        let natural = input.outputFormat(forBus: 0)
        guard natural.sampleRate > 0, natural.channelCount > 0, let resampler = Resampler(from: natural, to: Self.format) else {
            throw CocoaError(.featureUnsupported)
        }
        input.installTap(onBus: 0, bufferSize: 2048, format: natural) { [weak self] buffer, _ in
            if let piece = resampler.convert(buffer) { self?.take(piece) }
        }
        engine.prepare()
        try engine.start()
    }

    func stop() {
        engine.inputNode.removeTap(onBus: 0)
        engine.stop()
        state.withLock { $0.isOpen = false }
    }

    #if DEBUG
    private func play(_ speech: sending AVAudioFile) throws {
        guard let resampler = Resampler(from: speech.processingFormat, to: Self.format) else { throw CocoaError(.featureUnsupported) }
        _ = Task.detached { [weak self] in
            while speech.framePosition < speech.length, let piece = AVAudioPCMBuffer(pcmFormat: speech.processingFormat, frameCapacity: 2048) {
                try speech.read(into: piece)
                if let small = resampler.convert(piece) { self?.take(small) }
                try await Task.sleep(for: .seconds(Double(piece.frameLength) / speech.processingFormat.sampleRate))
            }
        }
    }
    #endif

    private func take(_ piece: AVAudioPCMBuffer) {
        guard let samples = piece.int16ChannelData?[0], piece.frameLength > 0 else { return }
        let count = Int(piece.frameLength)
        var sum: Float = 0
        for i in 0..<count {
            let s = Float(samples[i]) / 32768
            sum += s * s
        }
        // speech is about -45 to -15 decibels
        let decibels = 10 * log10(max(sum / Float(count), 1e-10))
        state.withLock {
            guard $0.isOpen else { return }
            $0.samples.append(UnsafeBufferPointer(start: samples, count: count))
            $0.level = min(1, max(0, (decibels + 60) / 45))
        }
    }
}

/// Turns sound from one format into another, piece by piece. Used by one thread at a time.
private nonisolated final class Resampler: @unchecked Sendable {
    private let converter: AVAudioConverter
    private let target: AVAudioFormat

    init?(from source: AVAudioFormat, to target: AVAudioFormat) {
        guard let converter = AVAudioConverter(from: source, to: target) else { return nil }
        (self.converter, self.target) = (converter, target)
    }

    func convert(_ piece: AVAudioPCMBuffer) -> AVAudioPCMBuffer? {
        let room = Double(piece.frameLength) * target.sampleRate / piece.format.sampleRate
        guard let out = AVAudioPCMBuffer(pcmFormat: target, frameCapacity: AVAudioFrameCount(room) + 64) else { return nil }
        // the converter asks for more until it is told that there is none
        nonisolated(unsafe) var next: AVAudioPCMBuffer? = piece
        let status = converter.convert(to: out, error: nil) { _, state in
            defer { next = nil }
            state.pointee = next == nil ? .noDataNow : .haveData
            return next
        }
        return status == .error || out.frameLength == 0 ? nil : out
    }
}

/// Opening the microphone can take a moment, so it happens away from the main thread, and one after the other.
actor Microphone {
    static let shared = Microphone()
    private var current: ObjectIdentifier?

    func open() throws -> Recording {
        let session = AVAudioSession.sharedInstance()
        try session.setCategory(.record, mode: .default)
        try session.setActive(true)
        let recording = Recording()
        try recording.start()
        current = ObjectIdentifier(recording)
        return recording
    }

    /// Lets music go on, unless the next recording has already begun.
    func close(_ recording: Recording) {
        recording.stop()
        guard current == ObjectIdentifier(recording) else { return }
        current = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}
