import GroschenCore
import UIKit
import UserNotifications

/// Says when an admin has a question or has decided something. The iPhone itself notices it; nothing goes through a push service.
final class Questions: NSObject, UNUserNotificationCenterDelegate {
    static let shared = Questions()
    private static let key = "toldQuestions"
    private static let newsKey = "toldNews"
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
        /// Instead of title and text while the app is locked: says nothing about what it was.
        var short = "Rückfrage"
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
        switch parts[0] {
        case "beleg": return .receipt(parts[1])
        case "reise": return .trip(parts[1])
        // several at once: the app opens where it was
        default: return nil
        }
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
        let receipts = store.home.questions.compactMap { id in store.receipt(id).map { Question(key: "beleg/\(id)", title: "Rückfrage zu \($0.title)", text: $0.question) } }
        let trips = store.trips.filter { $0.status == .question }.compactMap { row in store.trip(row.id).map { Question(key: "reise/\(row.id)", title: "Rückfrage zu \(row.title)", text: $0.question) } }
        let all = receipts + trips
        let told = Set(UserDefaults.standard.stringArray(forKey: Self.key) ?? [])
        var (new, over) = Self.compare(all, told: told)
        if !new.isEmpty || !over.isEmpty { UserDefaults.standard.set(all.map(\.mark), forKey: Self.key) }
        if store.home.standing != .ready {
            UserDefaults.standard.removeObject(forKey: Self.newsKey)
        } else if let news = store.home.news?.map({ Question(key: $0.key, title: $0.title, text: $0.text, short: $0.short) }) {
            // what was decided before this iPhone was connected is old news
            if let told = UserDefaults.standard.stringArray(forKey: Self.newsKey) {
                let change = Self.compare(news, told: Set(told))
                new += change.new
                over += change.over
            }
            UserDefaults.standard.set(news.map(\.mark), forKey: Self.newsKey)
        }
        let center = UNUserNotificationCenter.current()
        center.setBadgeCount(all.count)
        center.removeDeliveredNotifications(withIdentifiers: over)
        guard UIApplication.shared.applicationState != .active else { return }
        for question in new {
            let content = UNMutableNotificationContent()
            content.title = UserDefaults.standard.bool(forKey: AppLock.key) ? question.short : question.title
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
