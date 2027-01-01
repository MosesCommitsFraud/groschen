import CoreImage
import GroschenScan
import Observation
import SwiftUI

/// Watches the pictures of the camera, decides when to shoot and keeps the pages.
@Observable
final class Scanner {
    enum Phase: Equatable {
        case starting, running
        /// The person has to allow it in the settings.
        case denied
        case broken(String)
    }

    private(set) var phase = Phase.starting
    private(set) var outline: Quad?
    private(set) var hint: ScanHint?
    private(set) var progress = 0.0
    private(set) var aspect: CGFloat = 0.75
    /// The picture itself, where there is no layer that shows it.
    private(set) var picture: CGImage?
    private(set) var isShooting = false
    /// Goes up with every shot.
    private(set) var flashes = 0
    private(set) var pages: [ScanPage] = []
    /// Parts of a long receipt that is being taken.
    private(set) var parts: [Shot] = []
    /// Pages that are still being made.
    private(set) var working = 0
    private(set) var light = false
    var isAutomatic = UserDefaults.standard.object(forKey: "scan.automatic") as? Bool ?? true {
        didSet { UserDefaults.standard.set(isAutomatic, forKey: "scan.automatic") }
    }
    /// The next shot takes the place of this page.
    var replaced: ScanPage.ID?

    @ObservationIgnored let source: any FrameSource
    @ObservationIgnored let folder = URL.temporaryDirectory.appending(path: "Aufnahme-\(UUID().uuidString)")
    @ObservationIgnored private var tracker = Tracker()
    @ObservationIgnored private var watching: Task<Void, Never>?
    /// What was taken last, small: to recognise the place on a long receipt, and to notice the next sheet.
    @ObservationIgnored private var last: CIImage?
    @ObservationIgnored private var darkSince: Date?
    /// The person has switched the light themselves.
    @ObservationIgnored private var lightIsChosen = false

    init() {
        #if DEBUG && targetEnvironment(simulator)
        source = StagedCamera()
        #else
        source = Camera()
        #endif
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    }

    func start() async {
        guard watching == nil else { return }
        do {
            try await source.start()
            phase = .running
        } catch CameraError.denied {
            phase = .denied
            return
        } catch {
            phase = .broken(error.localizedDescription)
            return
        }
        watching = Task { [weak self, frames = source.frames] in
            for await frame in frames {
                guard let self, !Task.isCancelled else { return }
                await self.look(at: frame)
            }
        }
    }

    func pause() {
        watching?.cancel()
        watching = nil
        source.stop()
        (outline, hint, progress, light) = (nil, nil, 0, false)
        tracker.forget()
    }

    func discard() {
        pause()
        try? FileManager.default.removeItem(at: folder)
    }

    func setLight(_ on: Bool, chosen: Bool = true) {
        light = on
        if chosen { lightIsChosen = true }
        source.setLight(on)
    }

    // ---- looking

    private struct Sight: Sendable {
        var quad: Quad?
        var quality: Quality?
        var moved: CGFloat?
        var isNew = false
        var picture: CGImage?
    }

    @concurrent nonisolated private static func measure(_ frame: Frame, last: CIImage?, isPart: Bool, draws: Bool) async -> Sight {
        var s = Sight()
        if draws { s.picture = PageMaker.render(frame.image) }
        s.quad = if let known = frame.quad { known } else { await PageFinder().find(in: frame.image) }
        guard let quad = s.quad else {
            s.quality = Quality(page: frame.image)
            return s
        }
        let page = PageMaker.straighten(frame.image, quad)
        s.quality = Quality(page: page)
        guard let last else { return s }
        let clean = PageMaker.clean(page)
        if !isPart {
            s.isNew = !Stitcher.isSame(last, clean)
        } else if let fit = Stitcher.fit(last, clean), fit.isCertain {
            s.moved = fit.top / (last.extent.height / last.extent.width)
        }
        return s
    }

    private func look(at frame: Frame) async {
        let s = await Self.measure(frame, last: last, isPart: !parts.isEmpty, draws: source.session == nil)
        guard watching != nil else { return }
        aspect = frame.aspect
        if let p = s.picture { picture = p }
        guard !isShooting else { return }
        let goal: ScanGoal = parts.isEmpty ? .page : .part(moved: s.moved)
        let v = tracker.see(s.quad, quality: s.quality, aspect: frame.aspect, goal: goal, isNew: s.isNew, at: Date.now.timeIntervalSinceReferenceDate)
        outline = v.outline
        hint = v.hint
        progress = isAutomatic ? v.progress : 0
        lightUp(s.quality)
        if v.shoot, isAutomatic { await shoot() }
    }

    private func lightUp(_ quality: Quality?) {
        guard !lightIsChosen, !light, source.hasLight, quality?.isDark == true else {
            darkSince = nil
            return
        }
        // a hand in front of the camera for a moment is no darkness
        if let darkSince, darkSince.timeIntervalSinceNow < -0.8 { setLight(true, chosen: false) } else { darkSince = darkSince ?? .now }
    }

    // ---- shooting

    func shoot() async {
        guard phase == .running, !isShooting else { return }
        isShooting = true
        defer { isShooting = false }
        let expected = outline
        flashes += 1
        guard let data = try? await source.shoot(), let shot = await PageWork.keep(data, near: expected, in: folder) else {
            phase = .broken(CameraError.failed.localizedDescription)
            return
        }
        tracker.didShoot()
        (progress, hint) = (0, nil)
        last = await Self.small(shot)
        if shot.quad.goesOn || !parts.isEmpty {
            parts.append(shot)
            if !shot.quad.goesOn { finishParts() }
        } else {
            await add([shot])
        }
    }

    @concurrent nonisolated private static func small(_ shot: Shot) async -> CIImage? {
        guard let image = CIImage(contentsOf: shot.url) else { return nil }
        let page = PageMaker.page(image, shot.quad)
        let scale = 400 / page.extent.width
        return PageMaker.render(page.transformed(by: CGAffineTransform(scaleX: scale, y: scale))).map { CIImage(cgImage: $0) }
    }

    /// The long receipt is complete, or the person has enough of it.
    func finishParts() {
        let shots = parts
        parts = []
        guard !shots.isEmpty else { return }
        Task { await add(shots) }
    }

    private func add(_ shots: [Shot]) async {
        working += 1
        defer { working -= 1 }
        if let page = await PageWork.page(shots, in: folder) {
            insert([page])
        } else {
            // not sure how they belong together: each a page of its own, so that nothing is missing or there twice
            var single: [ScanPage] = []
            for shot in shots {
                if let page = await PageWork.page([shot], in: folder) { single.append(page) }
            }
            insert(single)
        }
    }

    private func insert(_ new: [ScanPage]) {
        if let replaced, let i = pages.firstIndex(where: { $0.id == replaced }) {
            pages.replaceSubrange(i...i, with: new)
        } else {
            pages += new
        }
        replaced = nil
    }

    // ---- pages

    /// From the photo library.
    func take(_ pictures: [Data]) async {
        working += 1
        defer { working -= 1 }
        for data in pictures {
            if let page = await PageWork.take(data, in: folder) { insert([page]) }
        }
    }

    func setCorners(_ quad: Quad, of page: ScanPage) async {
        guard page.shots.count == 1 else { return }
        var shot = page.shots[0]
        shot.quad = quad
        working += 1
        defer { working -= 1 }
        guard let new = await PageWork.page([shot], in: folder), let i = pages.firstIndex(where: { $0.id == page.id }) else { return }
        pages[i] = new
    }

    func turn(_ page: ScanPage) async {
        guard let quad = page.shots.first?.quad else { return }
        await setCorners(quad.turned(3), of: page)
    }

    func remove(_ id: ScanPage.ID) {
        pages.removeAll { $0.id == id }
        last = nil
        tracker.forget()
    }

    func move(_ id: ScanPage.ID, to other: ScanPage.ID) {
        guard id != other, let from = pages.firstIndex(where: { $0.id == id }), let to = pages.firstIndex(where: { $0.id == other }) else { return }
        pages.move(fromOffsets: [from], toOffset: to > from ? to + 1 : to)
    }

    /// Hands the pages in. The pictures move along, so nothing is left behind.
    func handIn(to inbox: Inbox, id: String, receipt: String?) throws {
        let place = try inbox.prepare()
        var entry = InboxEntry(id: id, created: Int64(Date.now.timeIntervalSince1970), receipt: receipt)
        for (i, page) in pages.enumerated() {
            let name = pages.count > 1 ? "Foto \(i + 1)" : "Foto"
            var file = InboxEntry.File(name: "\(name).jpg", path: "\(i)-original.jpg")
            if page.shots.count > 1, let pdf = PageMaker.pdf(page.shots.map(\.url)) {
                file = InboxEntry.File(name: "\(name).pdf", path: "\(i)-original.pdf")
                try pdf.write(to: place.appending(path: file.path))
            } else {
                try FileManager.default.copyItem(at: page.shots[0].url, to: place.appending(path: file.path))
            }
            file.pages = ["\(i)-seite.jpg"]
            try FileManager.default.copyItem(at: page.url, to: place.appending(path: file.pages[0]))
            entry.files.append(file)
        }
        try inbox.hand(in: place, entry)
        discard()
    }
}
