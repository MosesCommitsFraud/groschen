import Foundation

/// A new receipt on its way into the app: a folder with the files and a note about them. The camera, the file picker and
/// the share extension all put it here, and the app takes it in exactly once, even if it is closed in between.
nonisolated struct InboxEntry: Codable, Sendable {
    struct File: Codable, Sendable {
        var name: String
        /// In the folder of the entry.
        var path: String
        /// Finished pages, if there are any already. Otherwise the app makes them.
        var pages: [String] = []
    }

    /// The receipt gets the same id, which is how the app knows that it has it.
    var id: String
    /// Seconds since 1970.
    var created: Int64
    /// Files for a receipt that exists already.
    var receipt: String?
    var spoken = ""
    var files: [File] = []
}

nonisolated struct Inbox: Sendable {
    let folder: URL
    private static let note = "beleg.json"

    /// The folder that the app and its extension share. Without the right signature there is none.
    static let group: Inbox? = {
        let group = Bundle.main.object(forInfoDictionaryKey: "GroschenAppGroup") as? String ?? ""
        return group.isEmpty ? nil : FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group).map { Inbox(folder: $0.appending(path: "Eingang")) }
    }()

    /// What the app uses; its own things come in even where the group is missing.
    static let shared = group ?? Inbox(folder: .applicationSupportDirectory.appending(path: "Eingang"))

    /// A folder to put the files into. It does not count before `hand(in:)`.
    func prepare() throws -> URL {
        let new = folder.appending(path: ".neu-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: new, withIntermediateDirectories: true)
        return new
    }

    /// All or nothing: renaming a folder happens in one step.
    func hand(in prepared: URL, _ entry: InboxEntry) throws {
        try JSONEncoder().encode(entry).write(to: prepared.appending(path: Self.note))
        try FileManager.default.moveItem(at: prepared, to: folder.appending(path: entry.id))
    }

    /// Oldest first.
    func waiting() -> [(entry: InboxEntry, folder: URL)] {
        let all = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)) ?? []
        return all
            .compactMap { place in
                guard let data = try? Data(contentsOf: place.appending(path: Self.note)), let entry = try? JSONDecoder().decode(InboxEntry.self, from: data) else { return nil }
                return (entry, place)
            }
            .sorted { $0.0.created < $1.0.created }
    }

    func remove(_ place: URL) {
        try? FileManager.default.removeItem(at: place)
    }

    /// What was begun and never handed in, for example because the extension was ended.
    func tidyUp() {
        let all = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: [.creationDateKey])) ?? []
        for place in all where place.lastPathComponent.hasPrefix(".neu-") {
            let made = (try? place.resourceValues(forKeys: [.creationDateKey]))?.creationDate ?? .distantPast
            if made.timeIntervalSinceNow < -24 * 3600 { remove(place) }
        }
    }
}

/// An id as the core makes them, for where the core is not: 128 random bits in Crockford's base32.
nonisolated enum EntryID {
    private static let letters = Array("0123456789ABCDEFGHJKMNPQRSTVWXYZ")

    static func new() -> String {
        var rest = UInt128.random(in: .min ... .max)
        // 26 letters hold 130 bits; the last two are zero
        var text = [letters[Int(rest & 7) << 2]]
        rest >>= 3
        for _ in 0..<25 {
            text.append(letters[Int(rest & 31)])
            rest >>= 5
        }
        return String(text.reversed())
    }
}
