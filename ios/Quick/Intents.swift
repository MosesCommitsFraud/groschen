import AppIntents
import Observation

/// What was asked for outside the app, until the app has a page to show it on.
@MainActor @Observable
final class QuickStart {
    enum Action { case scan, dictate }

    static let shared = QuickStart()
    var wanted: Action?
}

struct ScanIntent: AppIntent {
    static let title: LocalizedStringResource = "Beleg scannen"
    static let description = IntentDescription("Öffnet die Kamera von Groschen.")
    static var supportedModes: IntentModes { .foreground }

    func perform() async throws -> some IntentResult {
        await MainActor.run { QuickStart.shared.wanted = .scan }
        return .result()
    }
}

struct DictateIntent: AppIntent {
    static let title: LocalizedStringResource = "Ausgabe diktieren"
    static let description = IntentDescription("Öffnet Groschen und hört zu.")
    static var supportedModes: IntentModes { .foreground }

    func perform() async throws -> some IntentResult {
        await MainActor.run { QuickStart.shared.wanted = .dictate }
        return .result()
    }
}
