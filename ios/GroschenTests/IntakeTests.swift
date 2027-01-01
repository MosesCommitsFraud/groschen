import CoreGraphics
import CoreText
import Foundation
import GroschenCore
import GroschenScan
import GroschenStage
import ImageIO
import Testing
import UniformTypeIdentifiers
@testable import Groschen

private let samples = URL(filePath: #filePath).appending(path: "../../../crates/samples/files").standardized

/// On the virtual Macs of the CI nothing is recognised, and trying takes minutes.
private struct RecognitionWhereItWorks: SuiteTrait, TestTrait, TestScoping {
    var isRecursive: Bool { true }

    func provideScope(for test: Test, testCase: Test.Case?, performing function: @Sendable () async throws -> Void) async throws {
        if Reading.isPossible { return try await function() }
        try await Intake.$reader.withValue({ _ in ReadPage() }) { try await function() }
    }
}

/// Everything that is shared or picked goes through the inbox into the core.
@Suite(.serialized, RecognitionWhereItWorks()) struct IntakeTests {
    private let store: Store
    private let folder = URL.temporaryDirectory.appending(path: "Test-\(UUID().uuidString)")

    init() throws {
        store = try Store.demo()
        for left in store.inbox.waiting() { store.inbox.remove(left.folder) }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    private func hand(in files: [(String, Data)], id: String? = nil, receipt: String? = nil) throws -> InboxEntry {
        let place = try store.inbox.prepare()
        var entry = InboxEntry(id: id ?? store.core.newId(), created: 1_799_000_000, receipt: receipt)
        for (name, data) in files {
            try data.write(to: place.appending(path: name))
            entry.files.append(.init(name: name, path: name))
        }
        try store.inbox.hand(in: place, entry)
        return entry
    }

    private func sample(_ name: String) throws -> Data { try Data(contentsOf: samples.appending(path: "\(name).jpg")) }

    private func encode(_ data: Data, as type: UTType, orientation: CGImagePropertyOrientation = .up) throws -> Data {
        let image = try #require(CGImageSourceCreateWithData(data as CFData, nil).flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) })
        let out = NSMutableData()
        let to = try #require(CGImageDestinationCreateWithData(out, type.identifier as CFString, 1, nil))
        CGImageDestinationAddImage(to, image, [kCGImagePropertyOrientation: orientation.rawValue] as CFDictionary)
        #expect(CGImageDestinationFinalize(to))
        return out as Data
    }

    @Test func arrivesExactlyOnce() async throws {
        let entry = try hand(in: [("beleg.jpg", sample("tankstelle"))])
        // closed after it was taken in and before the folder was gone: it is still there at the next start
        let copy = folder.appending(path: "kopie")
        try FileManager.default.copyItem(at: store.inbox.folder.appending(path: entry.id), to: copy)
        await store.importer.run(store)
        #expect(store.inbox.waiting().isEmpty)
        let first = try #require(store.core.receipt(id: entry.id))
        #expect(first.files.count == 1)
        #expect(first.files[0].pictures.count == 1)

        try FileManager.default.copyItem(at: copy, to: store.inbox.folder.appending(path: entry.id))
        await store.importer.run(store)
        #expect(store.inbox.waiting().isEmpty)
        #expect(store.core.receipt(id: entry.id)?.files.count == 1)
        #expect(store.failure == nil)
    }

    @Test func whatIsHalfWrittenDoesNotCount() throws {
        let place = try store.inbox.prepare()
        try sample("taxi").write(to: place.appending(path: "a.jpg"))
        #expect(store.inbox.waiting().isEmpty)
        store.inbox.remove(place)
    }

    @Test(.enabled(if: Reading.isPossible)) func amountsAreReadOnTheDevice() async throws {
        try sample("tankstelle").write(to: folder.appending(path: "a.jpg"))
        let file = try await Intake.prepare(.init(name: "a.jpg", path: "a.jpg"), in: folder)
        #expect(file.text.contains("76,76") && file.text.contains("12,26"), "\(file.text)")
        try sample("restaurant").write(to: folder.appending(path: "b.jpg"))
        #expect(try await Intake.prepare(.init(name: "b.jpg", path: "b.jpg"), in: folder).codes.count == 1)
    }

    /// Without text the server doubts every amount: whatever way a receipt comes in, its text has to come along.
    @Test(.enabled(if: Reading.isPossible)) func everyWayInBringsTheText() async throws {
        // from the library, from Files or shared: as it is
        try encode(sample("restaurant"), as: .heic).write(to: folder.appending(path: "a.heic"))
        // from the camera: with finished pages
        try sample("taxi").write(to: folder.appending(path: "roh.jpg"))
        try sample("restaurant").write(to: folder.appending(path: "seite.jpg"))
        // a PDF without any text in it
        try Data(contentsOf: samples.appending(path: "scan.pdf")).write(to: folder.appending(path: "scan.pdf"))

        let library = try await Intake.prepare(.init(name: "a.heic", path: "a.heic"), in: folder)
        #expect(library.text.contains("105,00") && library.codes.count == 1)
        let camera = try await Intake.prepare(.init(name: "roh.jpg", path: "roh.jpg", pages: ["seite.jpg"]), in: folder)
        #expect(camera.text.contains("105,00") && camera.codes.count == 1)
        let scan = try await Intake.prepare(.init(name: "scan.pdf", path: "scan.pdf"), in: folder)
        #expect(scan.text.count > 50, "\(scan.text)")

        // from the share extension, which leaves the reading to the app
        let inbox = Inbox(folder: folder.appending(path: "Eingang"))
        let provider = try #require(NSItemProvider(contentsOf: samples.appending(path: "restaurant.jpg")))
        try await SharedItems.collect([provider], into: inbox).hand(to: inbox, id: EntryID.new(), note: "")
        let shared = try #require(inbox.waiting().first)
        let file = try await Intake.prepare(#require(shared.entry.files.first), in: shared.folder)
        #expect(file.text.contains("105,00") && file.codes.count == 1)
    }

    @Test func whatCannotBeReadInTheBackgroundWaits() async throws {
        let entry = try hand(in: [("beleg.jpg", sample("taxi"))])
        let prepare = store.importer.prepare
        store.importer.prepare = { _, _ in throw Intake.Later() }
        await store.importer.run(store)
        #expect(store.core.receipt(id: entry.id) == nil && store.inbox.waiting().count == 1 && store.failure == nil)
        store.importer.prepare = prepare
        await store.importer.run(store)
        #expect(store.core.receipt(id: entry.id)?.files.count == 1 && store.inbox.waiting().isEmpty)
    }

    /// The iPhone cannot look at it, with the app open: better without text than not at all.
    @Test func withoutRecognitionItIsSentAllTheSame() async throws {
        let entry = try hand(in: [("beleg.jpg", sample("taxi")), ("scan.pdf", Data(contentsOf: samples.appending(path: "scan.pdf")))])
        let broken: @Sendable (CGImage) async -> ReadPage = { _ in
            var page = ReadPage()
            page.hasFailed = true
            return page
        }
        await Intake.$reader.withValue(broken) { await store.importer.run(store) }
        #expect(store.core.receipt(id: entry.id)?.files.count == 2 && store.inbox.waiting().isEmpty && store.failure == nil)

        try sample("taxi").write(to: folder.appending(path: "a.jpg"))
        await #expect(throws: Intake.Later.self) {
            try await Intake.$reader.withValue(broken) { try await Intake.prepare(.init(name: "a.jpg", path: "a.jpg"), in: folder, mayWait: true) }
        }
    }

    @Test func whatIsHeldBackIsNotTakenIn() async throws {
        let entry = try hand(in: [("beleg.jpg", sample("taxi"))])
        store.importer.hold([entry])
        await store.importer.run(store)
        #expect(store.core.receipt(id: entry.id) == nil && store.unsent == Int(store.home.unsent) + 1)
        store.importer.release([entry])
        await store.importer.run(store)
        #expect(store.core.receipt(id: entry.id) != nil && store.inbox.waiting().isEmpty)
    }

    @Test func picturesOfAnyKindGetAnUprightPage() async throws {
        let original = try sample("hotel")
        for (name, type) in [("a.heic", UTType.heic), ("b.png", .png), ("c.jpg", .jpeg)] {
            // lies on its side, and says so
            try encode(original, as: type, orientation: .right).write(to: folder.appending(path: name))
            let file = try await Intake.prepare(.init(name: name, path: name), in: folder)
            let page = try #require(file.pages.first.flatMap { CGImageSourceCreateWithURL(URL(filePath: $0) as CFURL, nil) })
            #expect(CGImageSourceGetType(page) as String? == UTType.jpeg.identifier)
            let image = try #require(CGImageSourceCreateImageAtIndex(page, 0, nil))
            #expect(image.width > image.height, "\(name) was turned")
        }
    }

    @Test func pdfsKeepTheirTextAndGetPictures() async throws {
        let data = NSMutableData()
        var box = CGRect(x: 0, y: 0, width: 420, height: 595)
        let c = try #require(CGDataConsumer(data: data).flatMap { CGContext(consumer: $0, mediaBox: &box, nil) })
        for text in ["Rechnung 4711 vom 12.01.2027", "Gesamtbetrag 252,00 EUR"] {
            c.beginPDFPage(nil)
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [.font: CTFontCreateWithName("Helvetica" as CFString, 18, nil)]))
            c.textPosition = CGPoint(x: 40, y: 500)
            CTLineDraw(line, c)
            c.endPDFPage()
        }
        c.closePDF()
        try (data as Data).write(to: folder.appending(path: "r.pdf"))
        let file = try await Intake.prepare(.init(name: "r.pdf", path: "r.pdf"), in: folder)
        #expect(file.pages.count == 2 && file.kind == "application/pdf")
        let pages = file.text.components(separatedBy: "\u{0C}")
        #expect(pages.count == 2 && pages[0].contains("4711") && pages[1].contains("252,00"))
        let image = try #require(CGImageSourceCreateWithURL(URL(filePath: file.pages[0]) as CFURL, nil).flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) })
        #expect(image.height > 2000)
    }

    @Test func invoicesInXMLAreTaken() async throws {
        let entry = try hand(in: [("rechnung.xml", Data("<?xml version=\"1.0\"?><Invoice/>".utf8))])
        await store.importer.run(store)
        #expect(store.core.receipt(id: entry.id)?.files.first?.kind == "text/xml")
    }

    @Test func whatIsNoReceiptIsRefusedWithAReason() async throws {
        let entry = try hand(in: [("notizen.txt", Data("Hallo".utf8))])
        await store.importer.run(store)
        #expect(store.failure?.contains("notizen.txt") == true)
        #expect(store.core.receipt(id: entry.id) == nil && store.inbox.waiting().isEmpty)
    }

    @Test func whatIsEnteredByHand() throws {
        func values(_ amount: String) -> [FieldText] {
            [FieldText(field: .currency, text: "EUR"), FieldText(field: .gross, text: amount), FieldText(field: .what, text: "Parkuhr"), FieldText(field: .date, text: "2027-01-08")]
        }
        #expect(store.add(values("4,5")))
        let row = try #require(store.overview(.all(search: "Parkuhr")).months.flatMap(\.rows).first { $0.amount == "4,50\u{a0}€" })
        #expect(store.receipt(row.id)?.field(.date).raw == "2027-01-08")
        #expect(!store.add(values("viel")) && store.failure != nil)
    }

    @Test func moreForAReceiptThatIsThere() async throws {
        let receipt = try #require(store.overview(.all(search: "Tankstelle")).months.first?.rows.first?.id)
        let before = try #require(store.core.receipt(id: receipt)).files.count
        _ = try hand(in: [("seite.jpg", sample("taxi"))], receipt: receipt)
        await store.importer.run(store)
        #expect(store.core.receipt(id: receipt)?.files.count == before + 1)
    }

    @Test func aPageMadeOfPartsKeepsAllShots() async throws {
        var shots: [Shot] = []
        for name in ["taxi", "parken"] {
            let url = folder.appending(path: "\(name).jpg")
            try sample(name).write(to: url)
            shots.append(Shot(url: url, quad: .full))
        }
        // two different receipts do not become one page
        #expect(await PageWork.page(shots, in: folder) == nil)
        let pdf = try #require(PageMaker.pdf(shots.map(\.url)))
        #expect(CGPDFDocument(CGDataProvider(data: pdf as CFData)!)?.numberOfPages == 2)
    }

    private func shared(_ name: String, _ data: Data, as type: UTType) -> NSItemProvider {
        let provider = NSItemProvider()
        provider.suggestedName = name
        provider.registerDataRepresentation(forTypeIdentifier: type.identifier, visibility: .all) { done in
            done(data, nil)
            return nil
        }
        return provider
    }

    @Test func whatOtherAppsShareArrives() async throws {
        let text = NSItemProvider(object: "https://example.com" as NSString)
        // Mail knows an attachment only as data
        let providers = [text, shared("rechnung.jpg", try sample("hotel"), as: .data), shared("Foto", try sample("taxi"), as: .jpeg)]
        let items = try await SharedItems.collect(providers, into: store.inbox)
        #expect(items.files.map(\.name) == ["rechnung.jpg", "Foto.jpeg"])
        // nothing counts before the button is pressed
        #expect(store.inbox.waiting().isEmpty)
        let id = EntryID.new()
        try items.hand(to: store.inbox, id: id, note: " Messe ")
        await store.importer.run(store)
        let receipt = try #require(store.receipt(id))
        #expect(receipt.files.count == 2 && receipt.spoken == "Messe" && store.inbox.waiting().isEmpty)
    }

    @Test func withoutAReceiptNothingIsShared() async throws {
        await #expect(throws: SharedItems.Problem.self) {
            _ = try await SharedItems.collect([NSItemProvider(object: "nur Text" as NSString)], into: store.inbox)
        }
        let left = try FileManager.default.contentsOfDirectory(atPath: store.inbox.folder.path(percentEncoded: false))
        #expect(left.isEmpty)
    }

    @Test func oneUselessFileDoesNotTakeTheOthersWithIt() async throws {
        let entry = try hand(in: [("beleg.jpg", sample("taxi")), ("kaputt.pdf", Data("%PDF-1.4 kaputt".utf8))])
        await store.importer.run(store)
        #expect(store.receipt(entry.id)?.files.count == 1 && store.failure?.contains("kaputt.pdf") == true)
    }

    @Test func idsAreLikeThoseOfTheCore() {
        let ids = Set((0..<200).map { _ in EntryID.new() })
        #expect(ids.count == 200 && ids.allSatisfy { $0.count == 26 && "048CGMRW".contains($0.last!) })
    }
}
