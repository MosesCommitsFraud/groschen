import Foundation
import WidgetKit

/// The little the widget shows, left by the app in the folder they share.
nonisolated struct Snapshot: Codable, Equatable, Sendable {
    /// "508,50 €"; empty while the app is locked or not connected.
    var open = ""
    var questions = 0

    private static let url: URL? = {
        let group = Bundle.main.object(forInfoDictionaryKey: "GroschenAppGroup") as? String ?? ""
        return group.isEmpty ? nil : FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)?.appending(path: "widget.json")
    }()

    static func read() -> Snapshot {
        url.flatMap { try? Data(contentsOf: $0) }.flatMap { try? JSONDecoder().decode(Snapshot.self, from: $0) } ?? Snapshot()
    }

    func write() {
        guard let url = Self.url, self != Self.read(), let data = try? JSONEncoder().encode(self) else { return }
        try? data.write(to: url, options: .atomic)
        WidgetCenter.shared.reloadAllTimelines()
    }
}
