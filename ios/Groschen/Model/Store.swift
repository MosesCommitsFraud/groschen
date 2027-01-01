import Foundation
import GroschenCore
import Observation

/// What the core says, for the views. Every function of the core that changes something makes it tell its observer, and
/// everything shown is read again.
@Observable
final class Store {
    @ObservationIgnored let core: Core
    @ObservationIgnored let inbox: Inbox
    let importer = Importer()
    private(set) var home: Home
    /// Goes up with every change; views that read from the core depend on it.
    private(set) var revision = 0
    var toast: Toast?
    /// Shown as an alert.
    var failure: String?

    @ObservationIgnored private var listening: Task<Void, Never>?

    private init(core: Core, changes: Changes, inbox: Inbox) {
        (self.core, self.inbox) = (core, inbox)
        home = core.home()
        listening = Task { [weak self] in
            for await _ in changes.stream {
                guard let self else { return }
                self.refresh()
            }
        }
    }

    isolated deinit {
        listening?.cancel()
    }

    static func open() throws -> Store {
        let folder = URL.applicationSupportDirectory.appending(path: "Groschen")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // the key does not go into a backup, so the copy would be of no use there
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var place = folder
        try place.setResourceValues(values)
        let changes = Changes()
        return Store(core: try Core.open(folder: folder.path(percentEncoded: false), device: deviceName, observer: changes, secrets: Keychain()), changes: changes, inbox: .shared)
    }

    /// Made-up receipts, gone with the next start. Launch argument `-noAI YES`: as if the server had no AI.
    static func demo() throws -> Store {
        let changes = Changes()
        let folder = URL.temporaryDirectory.appending(path: "Vorschau")
        return Store(core: try Core.demo(folder: folder.path(percentEncoded: false), ai: !UserDefaults.standard.bool(forKey: "noAI"), observer: changes, secrets: NoSecrets()), changes: changes, inbox: Inbox(folder: .temporaryDirectory.appending(path: "Vorschau-Eingang")))
    }

    private func refresh() {
        let now = core.home(), wasReady = home.standing == .ready
        if now != home { home = now }
        revision += 1
        if !wasReady, home.standing == .ready { takeIn() }
        guard !home.demo else { return }
        Questions.shared.tell(self)
        leaveSnapshot()
    }

    /// For the widget. Whoever locks the app does not want the sum on the home screen either.
    func leaveSnapshot() {
        let isHidden = home.standing != .ready || UserDefaults.standard.bool(forKey: AppLock.key)
        Snapshot(open: isHidden ? "" : home.open, questions: isHidden ? 0 : home.questions.count).write()
    }

    /// Everything there is to do with the server, once.
    func exchange() async {
        if home.standing == .ready { await importer.run(self) }
        try? await core.sync()
        refresh()
    }

    /// Turns what waits in the inbox into receipts.
    func takeIn() {
        // without a server nobody would read them; they wait
        guard home.demo || home.standing == .ready else { return }
        Task { await importer.run(self) }
    }

    func overview(_ query: Query) -> Overview {
        _ = revision
        return core.overview(query: query)
    }

    func receipt(_ id: String) -> ReceiptInfo? {
        _ = revision
        return core.receipt(id: id)
    }

    var trips: [TripRow] {
        _ = revision
        return core.trips()
    }

    func trip(_ id: String) -> TripInfo? {
        _ = revision
        return core.trip(id: id)
    }

    var choices: Choices {
        _ = revision
        return core.choices()
    }

    /// Does something and says why if it does not work. Returns whether it did.
    @discardableResult
    func attempt(_ work: () throws -> Void) -> Bool {
        do {
            try work()
            refresh()
            return true
        } catch {
            failure = message(of: error)
            return false
        }
    }

    /// An expense without a receipt. Returns its id.
    func add(what: String, amount: String, day: Date) -> String? {
        let id = core.newId()
        let values = [FieldText(field: .what, text: what), FieldText(field: .gross, text: amount), FieldText(field: .date, text: day.isoDay)]
        return attempt { try core.add(id: id, created: Int64(Date.now.timeIntervalSince1970), files: [], spoken: "", values: values) } ? id : nil
    }

    func delete(_ receipt: String) -> Bool {
        attempt { try core.delete(receipt: receipt) } && {
            toast = Toast(text: "Beleg gelöscht") { [weak self] in
                self?.attempt { try self?.core.restore(receipt: receipt) }
            }
            return true
        }()
    }

    func delete(trip id: String) -> Bool {
        guard let draft = trip(id)?.draft, attempt({ try core.deleteTrip(trip: id) }) else { return false }
        toast = Toast(text: "Reise gelöscht") { [weak self] in
            self?.attempt { try self?.core.putTrip(draft: draft) }
        }
        return true
    }

    /// Off the server, and everything here is deleted.
    func leave() async {
        do {
            try await core.leave()
            for old in inbox.waiting() { inbox.remove(old.folder) }
        } catch {
            failure = message(of: error)
        }
    }

    /// What no server has yet, with what still waits in the inbox.
    var unsent: Int { Int(home.unsent) + inbox.waiting().count }

    /// With another server than before, what was meant for the old one goes.
    func join(_ code: String, name: String, isOtherServer: Bool) async throws {
        let old = isOtherServer ? inbox.waiting() : []
        // the core may be ready before this function goes on
        importer.hold(old.map(\.entry))
        defer { importer.release(old.map(\.entry)) }
        try await core.join(code: code, name: name)
        for o in old { inbox.remove(o.folder) }
    }

    /// For pull to refresh. Being offline is shown in the list and needs no alert.
    func sync() async {
        do {
            try await core.sync()
        } catch CoreError.Offline {
        } catch {
            failure = message(of: error)
        }
    }
}

func message(of error: any Error) -> String {
    switch error {
    case CoreError.Offline(let text), CoreError.Message(let text): text
    default: error.localizedDescription
    }
}
