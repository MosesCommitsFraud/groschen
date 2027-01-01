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

    /// Asked for when it makes sense: as soon as the first receipt is on its way to somebody who may have a question.
    func askOnce() {
        Task { _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound, .badge]) }
    }

    /// Each question once, and not while the person is looking at the app.
    func tell(_ store: Store) {
        guard !store.home.demo else { return }
        let receipts = store.home.questions.compactMap { id in store.receipt(id).map { (key: "beleg/\(id)", title: $0.title, text: $0.question) } }
        let trips = store.trips.filter { $0.status == .question }.compactMap { row in store.trip(row.id).map { (key: "reise/\(row.id)", title: row.title, text: $0.question) } }
        let all = receipts + trips
        let told = Set(UserDefaults.standard.stringArray(forKey: Self.key) ?? [])
        let now = all.map { "\($0.key) \($0.text)" }
        if Set(now) != told { UserDefaults.standard.set(now, forKey: Self.key) }
        let center = UNUserNotificationCenter.current()
        center.setBadgeCount(all.count)
        center.removeDeliveredNotifications(withIdentifiers: told.subtracting(now).compactMap { $0.split(separator: " ").first.map(String.init) })
        guard UIApplication.shared.applicationState != .active else { return }
        for question in all where !told.contains("\(question.key) \(question.text)") {
            let content = UNMutableNotificationContent()
            content.title = UserDefaults.standard.bool(forKey: AppLock.key) ? "Rückfrage" : "Rückfrage zu \(question.title)"
            content.body = UserDefaults.standard.bool(forKey: AppLock.key) ? "" : question.text
            content.sound = .default
            center.add(UNNotificationRequest(identifier: question.key, content: content, trigger: nil))
        }
    }

    nonisolated func userNotificationCenter(_ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse) async {
        let parts = response.notification.request.identifier.split(separator: "/").map(String.init)
        guard parts.count == 2 else { return }
        await MainActor.run {
            let route: Route = parts[0] == "reise" ? .trip(parts[1]) : .receipt(parts[1])
            if let open { open(route) } else { waiting = route }
        }
    }
}
