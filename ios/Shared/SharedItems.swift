import Foundation
import UniformTypeIdentifiers

/// Puts what another app shares into the inbox. Files are copied on disk and never loaded: a share extension may use only
/// little memory.
nonisolated struct SharedItems: Sendable {
    enum Problem: LocalizedError {
        case nothing, noGroup

        var errorDescription: String? {
            switch self {
            case .nothing: "Darin ist weder Bild noch PDF noch XML."
            case .noGroup: "Groschen ist auf diesem iPhone nicht vollständig eingerichtet."
            }
        }
    }

    private static let kinds: [UTType] = [.pdf, .image, .xml]

    let folder: URL
    var files: [InboxEntry.File]

    /// Copies everything usable into a folder that does not count yet.
    @MainActor static func collect(_ providers: [NSItemProvider], into inbox: Inbox) async throws -> SharedItems {
        let folder = try inbox.prepare()
        var files: [InboxEntry.File] = []
        for provider in providers {
            guard let type = type(of: provider) else { continue }
            if let file = try? await copy(provider, type, as: files.count, to: folder) { files.append(file) }
        }
        guard !files.isEmpty else {
            inbox.remove(folder)
            throw Problem.nothing
        }
        return SharedItems(folder: folder, files: files)
    }

    func hand(to inbox: Inbox, id: String, note: String) throws {
        try inbox.hand(in: folder, InboxEntry(id: id, created: Int64(Date.now.timeIntervalSince1970), spoken: note.trimmingCharacters(in: .whitespacesAndNewlines), files: files))
    }

    /// The best of what an app offers: Mail calls an invoice only "data" but gives it its name.
    @MainActor private static func type(of provider: NSItemProvider) -> String? {
        let offered = provider.registeredTypeIdentifiers
        for kind in kinds {
            if let id = offered.first(where: { UTType($0)?.conforms(to: kind) ?? false }) { return id }
        }
        guard let name = provider.suggestedName, let type = UTType(filenameExtension: URL(filePath: name).pathExtension), kinds.contains(where: type.conforms) else { return nil }
        return offered.first { UTType($0)?.conforms(to: .data) ?? false }
    }

    @MainActor private static func copy(_ provider: NSItemProvider, _ type: String, as number: Int, to folder: URL) async throws -> InboxEntry.File {
        let suggested = provider.suggestedName
        return try await withCheckedThrowingContinuation { done in
            _ = provider.loadFileRepresentation(forTypeIdentifier: type) { url, error in
                // the file is gone as soon as this returns
                done.resume(with: Result {
                    guard let url else { throw error ?? Problem.nothing }
                    let ending = url.pathExtension.isEmpty ? UTType(type)?.preferredFilenameExtension ?? "bin" : url.pathExtension
                    let path = "\(number)-original.\(ending)"
                    try FileManager.default.copyItem(at: url, to: folder.appending(path: path))
                    var name = suggested.flatMap { $0.isEmpty ? nil : $0 } ?? url.lastPathComponent
                    if URL(filePath: name).pathExtension.isEmpty { name += ".\(ending)" }
                    return InboxEntry.File(name: name, path: path)
                })
            }
        }
    }
}
