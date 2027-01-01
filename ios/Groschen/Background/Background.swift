import BackgroundTasks
import UIKit

/// Sends what is waiting while the app is not open.
enum Background {
    private static let base = Bundle.main.bundleIdentifier ?? "groschen"
    private static let refresh = "\(base).refresh"
    private static let send = "\(base).send"

    /// Has to happen before the app has finished launching.
    static func register(_ session: Session) {
        for id in [refresh, send] {
            BGTaskScheduler.shared.register(forTaskWithIdentifier: id, using: .main) { task in
                MainActor.assumeIsolated { run(task, session) }
            }
        }
    }

    private static func run(_ task: BGTask, _ session: Session) {
        guard case .success(let store) = session.store, !store.home.demo, !store.home.alone else { return task.setTaskCompleted(success: true) }
        plan(store)
        var isOver = false
        let finish = { (success: Bool) in
            guard !isOver else { return }
            isOver = true
            task.setTaskCompleted(success: success)
        }
        task.expirationHandler = { MainActor.assumeIsolated { finish(false) } }
        Task {
            await store.exchange()
            finish(store.home.unsent == 0)
        }
    }

    /// The app goes to the back: a few seconds to finish, and appointments for the rest.
    static func begin(_ store: Store) {
        guard !store.home.demo, !store.home.alone, store.home.standing != .new else { return }
        plan(store)
        guard store.home.unsent > 0 || store.importer.count > 0 else { return }
        var id = UIBackgroundTaskIdentifier.invalid
        let end: @MainActor @Sendable () -> Void = {
            guard id != .invalid else { return }
            UIApplication.shared.endBackgroundTask(id)
            id = .invalid
        }
        id = UIApplication.shared.beginBackgroundTask(expirationHandler: end)
        Task {
            await store.exchange()
            end()
        }
    }

    private static func plan(_ store: Store) {
        let look = BGAppRefreshTaskRequest(identifier: refresh)
        look.earliestBeginDate = .now.addingTimeInterval(30 * 60)
        try? BGTaskScheduler.shared.submit(look)
        // gets minutes instead of seconds, for many pages over a slow line
        guard store.home.unsent > 0 || store.importer.count > 0 else { return BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: send) }
        let rest = BGProcessingTaskRequest(identifier: send)
        rest.requiresNetworkConnectivity = true
        try? BGTaskScheduler.shared.submit(rest)
    }
}
