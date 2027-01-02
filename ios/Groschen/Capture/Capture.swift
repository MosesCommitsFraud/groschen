import GroschenCore
import SwiftUI
import UniformTypeIdentifiers

/// What a receipt can come from.
enum CaptureKind: CaseIterable, Identifiable {
    case photo, file, dictation

    var id: Self { self }

    var label: String {
        switch self {
        case .photo: "Foto"
        case .file: "Datei"
        case .dictation: "Diktat"
        }
    }

    var glyph: Glyph {
        switch self {
        case .photo: .camera
        case .file: .file
        case .dictation: .microphone
        }
    }
}

/// What is being added right now, and to what.
@Observable
final class Capture {
    /// A receipt that gets more; nil = a new one.
    private(set) var receipt: String?
    var scans = false
    var picks = false
    /// What is entered by hand for a receipt that is there.
    var entry: EntryPage.Job?
    let dictation = Dictation()

    func start(_ kind: CaptureKind, for receipt: String? = nil) {
        self.receipt = receipt
        switch kind {
        case .photo: scans = true
        case .file: picks = true
        case .dictation: Task { await dictation.start() }
        }
    }
}

/// Everything that a new receipt can come from, over whatever page is open.
struct CaptureHost: ViewModifier {
    @Environment(Store.self) private var store
    @Environment(Navigator.self) private var navigator
    @Bindable var capture: Capture

    func body(content: Content) -> some View {
        content
            .fullScreenCover(isPresented: $capture.scans) {
                ScanScreen(receipt: capture.receipt) { takeIn($0) }.calmMotion()
            }
            .fileImporter(isPresented: $capture.picks, allowedContentTypes: [.pdf, .image, .xml], allowsMultipleSelection: true) { result in
                store.attempt { try handIn(result.get()) }
            }
            .fullScreenCover(item: $capture.entry) { job in
                NavigationStack { EntryPage(job: job).tint(.onAction) }.calmMotion()
            }
            .sheet(isPresented: Binding { capture.dictation.isActive } set: { if !$0 { capture.dictation.close() } }) {
                DictationSheet(dictation: capture.dictation).tint(.ink).calmMotion()
            }
    }

    private func handIn(_ urls: [URL]) throws {
        guard !urls.isEmpty else { return }
        let place = try store.inbox.prepare()
        var entry = InboxEntry(id: store.core.newId(), created: Int64(Date.now.timeIntervalSince1970), receipt: capture.receipt)
        for (i, url) in urls.enumerated() {
            let isOutside = url.startAccessingSecurityScopedResource()
            defer { if isOutside { url.stopAccessingSecurityScopedResource() } }
            let path = "\(i)-original.\(url.pathExtension.isEmpty ? "bin" : url.pathExtension)"
            try FileManager.default.copyItem(at: url, to: place.appending(path: path))
            entry.files.append(.init(name: url.lastPathComponent, path: path))
        }
        try store.inbox.hand(in: place, entry)
        takeIn(entry.id)
    }

    /// Without an AI a new receipt opens by itself: somebody has to enter what it says.
    private func takeIn(_ id: String) {
        guard capture.receipt == nil else { return store.takeIn() }
        // that is where it can be seen
        navigator.show([])
        guard !store.home.ai else { return store.takeIn() }
        let before = navigator.path
        Task {
            await store.importer.run(store)
            // whoever has gone on to another page meanwhile stays there
            if navigator.path == before, store.receipt(id)?.toFill == true { capture.entry = .fill(id) }
        }
    }
}
