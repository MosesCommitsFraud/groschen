import Foundation
import Synchronization

/// Waits for recognition only so long. Vision may not answer at all, and need not stop when it is asked to; a receipt
/// without recognised text is better than one that never arrives.
final class Patience: Sendable {
    private let limit: TimeInterval
    /// After it has once not answered, nobody waits for it again for this long: many pages would add up to minutes.
    private let pause: TimeInterval
    private let lostUntil = Mutex<Date>(.distantPast)

    init(limit: TimeInterval, pause: TimeInterval = 120) {
        (self.limit, self.pause) = (limit, pause)
    }

    /// nil: no answer in time. The work goes on by itself then, and what it finds is dropped.
    func wait<T: Sendable>(for work: @escaping @Sendable () async -> T) async -> T? {
        guard lostUntil.withLock({ $0 < .now }) else { return nil }
        let answer: T? = await withCheckedContinuation { waiting in
            let once = Once(waiting)
            let task = Task.detached(executorPreference: OwnThreads.shared, priority: .userInitiated) { once.answer(await work()) }
            // not a task: those could all be stuck behind other work
            DispatchQueue.global(qos: .userInitiated).asyncAfter(deadline: .now() + limit) {
                once.answer(nil)
                task.cancel()
            }
        }
        if answer == nil { lostUntil.withLock { $0 = .now.addingTimeInterval(pause) } }
        return answer
    }

    private final class Once<T: Sendable>: Sendable {
        private let waiting: Mutex<CheckedContinuation<T?, Never>?>

        init(_ waiting: CheckedContinuation<T?, Never>) { self.waiting = Mutex(waiting) }

        func answer(_ value: T?) {
            let first = waiting.withLock { w in
                defer { w = nil }
                return w
            }
            first?.resume(returning: value)
        }
    }
}

/// Threads apart from the few that all async work of the app shares: a call that never comes back keeps its thread, and
/// as many of them as there are cores would bring everything else to a stop.
private final class OwnThreads: TaskExecutor {
    static let shared = OwnThreads()
    private let queue = DispatchQueue(label: "recognition", qos: .userInitiated, attributes: .concurrent)

    func enqueue(_ job: consuming ExecutorJob) {
        let job = UnownedJob(job)
        queue.async { job.runSynchronously(on: self.asUnownedTaskExecutor()) }
    }
}
