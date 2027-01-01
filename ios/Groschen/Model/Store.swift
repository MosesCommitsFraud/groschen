import Foundation
import GroschenCore
import Observation

/// What the core says, for the views. Every function of the core that changes something makes it tell its observer, and
/// everything shown is read again.
@Observable
final class Store {
    @ObservationIgnored let core: Core
    private(set) var home: Home
    /// Goes up with every change; views that read from the core depend on it.
    private(set) var revision = 0
    var toast: Toast?
    /// Shown as an alert.
    var failure: String?

    @ObservationIgnored private var listening: Task<Void, Never>?

    private init(core: Core, changes: Changes) {
        self.core = core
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
        return Store(core: try Core.open(folder: folder.path(percentEncoded: false), device: deviceName, observer: changes, secrets: Keychain()), changes: changes)
    }

    /// Made-up receipts, gone with the next start.
    static func demo() throws -> Store {
        let changes = Changes()
        let folder = URL.temporaryDirectory.appending(path: "Vorschau")
        return Store(core: try Core.demo(folder: folder.path(percentEncoded: false), observer: changes, secrets: NoSecrets()), changes: changes)
    }

    private func refresh() {
        let now = core.home()
        if now != home { home = now }
        revision += 1
    }

    func overview(_ query: Query) -> Overview {
        _ = revision
        return core.overview(query: query)
    }

    func receipt(_ id: String) -> ReceiptInfo? {
        _ = revision
        return core.receipt(id: id)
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

    func delete(_ receipt: String) -> Bool {
        attempt { try core.delete(receipt: receipt) } && {
            toast = Toast(text: "Beleg gelöscht") { [weak self] in
                self?.attempt { try self?.core.restore(receipt: receipt) }
            }
            return true
        }()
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
