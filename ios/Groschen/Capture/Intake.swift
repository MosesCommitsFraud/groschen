import CoreGraphics
import Foundation
import GroschenCore
import GroschenScan
import PDFKit
import UIKit
import UniformTypeIdentifiers

/// Makes out of whatever arrives what the core wants: the original, a picture of every page, and what the iPhone can read.
nonisolated enum Intake {
    enum Problem: LocalizedError {
        case unusable(String)

        var errorDescription: String? {
            switch self {
            case .unusable(let name): "„\(name)“ ist weder Bild noch PDF noch XML."
            }
        }
    }

    /// Text and codes were not recognised because the app is in the background; once it is open, they are.
    struct Later: Error {}

    /// Another one in tests.
    @TaskLocal static var reader: @Sendable (CGImage) async -> ReadPage = { await TextReader.read($0) }

    /// More pages than that belong to no receipt; the original has them all.
    private static let maxPages = 40

    /// `folder`: where new pages may be written.
    /// `mayWait`: rather not at all than without what stands on it.
    @concurrent static func prepare(_ file: InboxEntry.File, in folder: URL, mayWait: Bool = false) async throws -> NewFile {
        let url = folder.appending(path: file.path)
        let path = url.path(percentEncoded: false)
        if !file.pages.isEmpty {
            let pages = file.pages.map { folder.appending(path: $0) }
            let read = try await read(pages, mayWait)
            return NewFile(name: file.name, kind: "", path: path, pages: pages.map { $0.path(percentEncoded: false) }, text: read.text, codes: read.codes)
        }
        let head = (try? FileHandle(forReadingFrom: url).read(upToCount: 64)) ?? Data()
        if head.starts(with: Data("%PDF".utf8)) {
            return try await pdf(file, url, in: folder, mayWait)
        }
        if let data = try? Data(contentsOf: url, options: .mappedIfSafe), PageWork.upright(data) != nil {
            return try await picture(file, data, path, in: folder, mayWait)
        }
        // whether it is XML is decided by the core, which looks at the content
        let isXML = UTType(filenameExtension: url.pathExtension)?.conforms(to: .xml) ?? false || String(decoding: head, as: UTF8.self).contains("<?xml")
        guard isXML else { throw Problem.unusable(file.name) }
        return NewFile(name: file.name, kind: "", path: path, pages: [], text: "", codes: [])
    }

    private static func picture(_ file: InboxEntry.File, _ data: Data, _ path: String, in folder: URL, _ mayWait: Bool) async throws -> NewFile {
        guard let page = await PageWork.take(data, in: folder) else { throw Problem.unusable(file.name) }
        let read = try await read([page.url], mayWait)
        return NewFile(name: file.name, kind: "", path: path, pages: [page.url.path(percentEncoded: false)], text: read.text, codes: read.codes)
    }

    private static func pdf(_ file: InboxEntry.File, _ url: URL, in folder: URL, _ mayWait: Bool) async throws -> NewFile {
        guard let pdf = PDFDocument(url: url), !pdf.isLocked, pdf.pageCount > 0 else { throw Problem.unusable(file.name) }
        var pages: [URL] = [], texts: [String] = [], codes: Set<String> = []
        for i in 0..<min(pdf.pageCount, maxPages) {
            guard let page = pdf.page(at: i), let image = draw(page), let jpeg = PageMaker.jpeg(image, quality: 0.8) else { continue }
            let to = folder.appending(path: "pdf-\(i).jpg")
            try jpeg.write(to: to)
            pages.append(to)
            // what the PDF says itself is exact; only scans have to be read
            let own = page.string?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            let read = await reader(image)
            codes.formUnion(read.codes)
            // a scan may carry a line of text of its own, a stamp for example: that is not all there is
            let isScan = own.count <= 20 || own.count * 2 < read.text.count
            if isScan, read.hasFailed, mayWait { throw Later() }
            texts.append(!isScan ? own : own.isEmpty ? read.text : "\(own)\n\(read.text)")
        }
        return NewFile(name: file.name, kind: "application/pdf", path: url.path(percentEncoded: false), pages: pages.map { $0.path(percentEncoded: false) }, text: texts.joined(separator: "\u{0C}"), codes: codes.sorted())
    }

    private static func draw(_ page: PDFPage) -> CGImage? {
        let box = page.bounds(for: .cropBox)
        let isTurned = page.rotation % 180 != 0
        let (w, h) = isTurned ? (box.height, box.width) : (box.width, box.height)
        guard w > 0, h > 0 else { return nil }
        let scale = min(2200 / max(w, h), 4)
        guard let c = CGContext(
            data: nil, width: Int(w * scale), height: Int(h * scale), bitsPerComponent: 8, bytesPerRow: 0,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        c.setFillColor(gray: 1, alpha: 1)
        c.fill(CGRect(x: 0, y: 0, width: c.width, height: c.height))
        c.scaleBy(x: scale, y: scale)
        // turns the page as it is meant to be seen and moves it to the corner
        page.draw(with: .cropBox, to: c)
        return c.makeImage()
    }

    private static func read(_ pages: [URL], _ mayWait: Bool) async throws -> ReadPage {
        var texts: [String] = [], codes: Set<String> = []
        for url in pages {
            guard let s = CGImageSourceCreateWithURL(url as CFURL, nil), let image = CGImageSourceCreateImageAtIndex(s, 0, nil) else { continue }
            let read = await reader(image)
            if read.hasFailed, mayWait { throw Later() }
            texts.append(read.text)
            codes.formUnion(read.codes)
        }
        return ReadPage(text: texts.joined(separator: "\u{0C}"), codes: codes.sorted())
    }
}

/// Takes in what waits in the inbox, one after the other.
@Observable
final class Importer {
    /// How many are being prepared.
    private(set) var count = 0
    /// Another one in tests.
    @ObservationIgnored var prepare: (InboxEntry.File, URL) async throws -> NewFile = { file, folder in
        try await Intake.prepare(file, in: folder, mayWait: UIApplication.shared.applicationState == .background)
    }
    @ObservationIgnored private var running: Task<Void, Never>?
    /// What did not work once is tried again with the next start, not all the time.
    @ObservationIgnored private var skipped: Set<String> = []

    private static func key(_ entry: InboxEntry) -> String { entry.id + (entry.receipt ?? "") }

    func hold(_ entries: [InboxEntry]) { skipped.formUnion(entries.map(Self.key)) }
    func release(_ entries: [InboxEntry]) { skipped.subtract(entries.map(Self.key)) }

    /// Returns when everything that was there is taken in.
    func run(_ store: Store) async {
        if let running { await running.value }
        let task = Task { [weak store] in
            guard let store else { return }
            await self.work(store)
        }
        running = task
        await task.value
    }

    /// Launch argument `-dieAt prepared|added`: ends the app the hard way in the middle of taking something in.
    private static func dieForTest(at step: String) {
        #if DEBUG
        if UserDefaults.standard.string(forKey: "dieAt") == step { kill(getpid(), SIGKILL) }
        #endif
    }

    private func work(_ store: Store) async {
        store.inbox.tidyUp()
        while let next = store.inbox.waiting().first(where: { !skipped.contains(Self.key($0.entry)) }) {
            count = store.inbox.waiting().count
            let entry = next.entry
            do {
                // taken in before, but the app was closed before the folder was gone
                if entry.receipt != nil || !store.core.knows(id: entry.id) {
                    var files: [NewFile] = [], unusable: Intake.Problem?
                    for file in entry.files {
                        do { files.append(try await prepare(file, next.folder)) } catch let problem as Intake.Problem { unusable = problem }
                    }
                    Self.dieForTest(at: "prepared")
                    #if DEBUG
                    if UserDefaults.standard.bool(forKey: "slowly") { try? await Task.sleep(for: .seconds(6)) }
                    #endif
                    // one that is of no use does not take the others with it
                    if let unusable {
                        store.failure = message(of: unusable)
                        if files.isEmpty, entry.spoken.isEmpty { throw unusable }
                    }
                    if let receipt = entry.receipt {
                        try store.core.addFiles(receipt: receipt, files: files)
                    } else {
                        try store.core.add(id: entry.id, created: entry.created, files: files, spoken: entry.spoken, values: [])
                    }
                }
                Self.dieForTest(at: "added")
                if !store.home.demo { Questions.shared.askOnce() }
                store.inbox.remove(next.folder)
            } catch is Intake.Later {
                // stays in the inbox; the app takes it in when it is opened
                break
            } catch is Intake.Problem {
                store.inbox.remove(next.folder)
            } catch {
                store.failure = message(of: error)
                skipped.insert(Self.key(entry))
            }
        }
        count = 0
    }
}
