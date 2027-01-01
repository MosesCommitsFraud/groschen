import GroschenCore
import UIKit
import UserNotifications

/// Says when an admin has a question. The iPhone itself notices it; nothing goes through a push service.
final class Questions: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Questions()
    private static let key = "toldQuestions"
    /// A page that a notification leads to, until the app shows it.
    var open: ((Route) -> Void)? {
        didSet {
            if let waiting, let open {
                open(waiting)
                self.waiting = nil
            }
        }
    }
    private var waiting: Route?

    struct Question: Equatable {
        /// "beleg/…" or "reise/…": what a notification leads to.
        let key: String
        let title: String
        let text: String
        /// Asked again in other words, it is a new question.
        var mark: String { "\(key) \(text)" }
    }

    /// What has not been told yet, and which notifications have been answered or replaced.
    static func compare(_ all: [Question], told: Set<String>) -> (new: [Question], over: [String]) {
        (all.filter { !told.contains($0.mark) },
         told.subtracting(all.map(\.mark)).compactMap { $0.split(separator: " ").first.map(String.init) }.sorted())
    }

    static func route(_ key: String) -> Route? {
        let parts = key.split(separator: "/").map(String.init)
        guard parts.count == 2 else { return nil }
        return parts[0] == "reise" ? .trip(parts[1]) : .receipt(parts[1])
    }

    /// Asked for when it makes sense: as soon as the first receipt is on its way to somebody who may have a question.
    func askOnce() {
        // not over another app; the next receipt asks again
        guard UIApplication.shared.applicationState == .active else { return }
        Task { _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) }
    }

    /// Each question once, and not while the person is looking at the app.
    func tell(_ store: Store) {
        guard !store.home.demo else { return }
        let receipts = store.home.questions.compactMap { id in store.receipt(id).map { Question(key: "beleg/\(id)", title: $0.title, text: $0.question) } }
        let trips = store.trips.filter { $0.status == .question }.compactMap { row in store.trip(row.id).map { Question(key: "reise/\(row.id)", title: row.title, text: $0.question) } }
        let all = receipts + trips
        let told = Set(UserDefaults.standard.stringArray(forKey: Self.key) ?? [])
        let (new, over) = Self.compare(all, told: told)
        if !new.isEmpty || !over.isEmpty { UserDefaults.standard.set(all.map(\.mark), forKey: Self.key) }
        let center = UNUserNotificationCenter.current()
        center.setBadgeCount(all.count)
        center.removeDeliveredNotifications(withIdentifiers: over)
        guard UIApplication.shared.applicationState != .active else { return }
        for question in new {
            let content = UNMutableNotificationContent()
            content.title = UserDefaults.standard.bool(forKey: AppLock.key) ? "Rückfrage" : "Rückfrage zu \(question.title)"
            content.body = UserDefaults.standard.bool(forKey: AppLock.key) ? "" : question.text
            content.sound = .default
            center.add(UNNotificationRequest(identifier: question.key, content: content, trigger: nil))
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let key = response.notification.request.identifier
        await MainActor.run {
            guard let route = Self.route(key) else { return }
            if let open { open(route) } else { waiting = route }
        }
    }
}
