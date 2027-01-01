import CoreGraphics
import CoreImage
import Foundation
import GroschenStage
import Testing
@testable import GroschenScan

/// A receipt of several under each other, far too long for one shot.
private func longPaper(_ names: [String]) throws -> CGImage {
    let all = try names.map { try paper($0) }
    let (w, h) = (all[0].width, all.reduce(0) { $0 + $1.height })
    let c = try #require(CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
    var y = h
    for i in all {
        y -= i.height
        c.draw(i, in: CGRect(x: 0, y: y, width: w, height: i.height))
    }
    return try #require(c.makeImage())
}

/// Shoots a window of the paper, as high as the stage is for its width, the way a hand does: each time a little different. Returns the finished part.
func part(_ long: CGImage, from top: Int, height: Int, hand: CGFloat) async throws -> CIImage {
    let window = try #require(long.cropping(to: CGRect(x: 0, y: top, width: long.width, height: height)))
    var stage = Stage()
    stage.size = CGSize(width: 1512, height: 2016)
    stage.noise = 0.02
    stage.shadow = 0.3
    // the paper goes on beyond the picture at the top and the bottom
    stage.quad = Quad(
        topLeft: CGPoint(x: 0.2 + hand, y: -0.02), topRight: CGPoint(x: 0.76 - hand * 0.5, y: -0.03),
        bottomRight: CGPoint(x: 0.79 + hand * 0.4, y: 1.03), bottomLeft: CGPoint(x: 0.17 - hand, y: 1.02))
    let shot = CIImage(cgImage: try #require(stage.shoot(window)))
    let quad = try #require(await PageFinder().find(in: shot, exact: true))
    let page = try #require(PageMaker.render(PageMaker.page(shot, quad, isPart: true)))
    look(page, "part-\(top)")
    return CIImage(cgImage: page)
}

@Suite(.serialized) struct LongTests {
    @Test func partsBecomeOnePage() async throws {
        let long = try longPaper(["buero", "baeckerei", "schweiz", "tankstelle"])
        let height = 1210
        var parts: [CIImage] = []
        for (i, top) in stride(from: 0, to: long.height - height + 700, by: 740).enumerated() {
            parts.append(try await part(long, from: min(top, long.height - height), height: height, hand: [0.0, 0.012, -0.01, 0.006][i % 4]))
        }
        #expect(parts.count >= 3)
        let whole = try #require(Stitcher.join(parts))
        let page = try #require(PageMaker.render(whole))
        look(page, "long")
        let (want, have) = (Double(long.height) / Double(long.width), Double(page.height) / Double(page.width))
        #expect(abs(have / want - 1) < 0.1, "\(have) instead of \(want)")
        guard Reading.isPossible else { return }
        let text = await TextReader.read(page).text
        // every line once, none cut and none twice
        for line in ["43,45", "Textmarker 4er", "Brezel 1,10", "Kaffee groß", "9,20", "TOTAL CHF", "24.50", "Scheibenreiniger", "76,76", "64,50", "Beleg 20931", "Umtausch nur mit Beleg"] {
            let n = text.components(separatedBy: line).count - 1
            #expect(n == (["43,45"].contains(line) ? 2 : 1), "\(line) is there \(n) times in:\n\(text)")
        }
    }

    @Test func whatDoesNotBelongTogetherStaysApart() async throws {
        for (i, x) in truth.enumerated() {
            for y in truth.dropFirst(i + 1) {
                let fit = Stitcher.fit(CIImage(cgImage: try paper(x.name)), CIImage(cgImage: try paper(y.name)))
                #expect(fit?.isCertain != true, "\(x.name) \(y.name)")
            }
        }
        // no overlap at all
        let long = try longPaper(["buero", "baeckerei", "schweiz", "tankstelle"])
        let (x, y) = (try await part(long, from: 0, height: 1210, hand: 0), try await part(long, from: 1480, height: 1210, hand: 0))
        #expect(Stitcher.join([x, y]) == nil)
    }

    @Test func theNextSheetIsTakenForANewOne() async throws {
        func seen(_ name: String, tilt: CGFloat) async throws -> CIImage {
            let paper = try paper(name)
            var stage = Stage()
            stage.size = CGSize(width: 756, height: 1008)
            stage.lay(paper, tilt: tilt)
            let shot = CIImage(cgImage: try #require(stage.shoot(paper)))
            return PageMaker.page(shot, try #require(await PageFinder().find(in: shot)))
        }
        let names = truth.map(\.name)
        for a in names {
            let first = try await seen(a, tilt: 0.03)
            let again = Stitcher.likeness(first, try await seen(a, tilt: 0.01))
            #expect(again > 0.72, "\(a) \(again)")
            for b in names where b != a {
                let other = Stitcher.likeness(first, try await seen(b, tilt: 0.03))
                #expect(other < 0.62, "\(a) \(b) \(other)")
            }
        }
    }

    @Test func equalLinesAreNotGuessed() throws {
        // a list of nothing but the same line: it fits everywhere
        let c = try #require(CGContext(data: nil, width: 400, height: 900, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        c.setFillColor(gray: 1, alpha: 1)
        c.fill(CGRect(x: 0, y: 0, width: 400, height: 900))
        c.setFillColor(gray: 0.1, alpha: 1)
        for y in stride(from: 10, to: 900, by: 30) {
            for x in stride(from: 40, to: 340, by: 22) { c.fill(CGRect(x: x, y: y, width: 12, height: 14)) }
        }
        let image = CIImage(cgImage: try #require(c.makeImage()))
        #expect(Stitcher.join([image, image]) == nil)
    }
}

@Suite struct TrackerTests {
    private let page = Quad(topLeft: CGPoint(x: 0.2, y: 0.1), topRight: CGPoint(x: 0.8, y: 0.1), bottomRight: CGPoint(x: 0.8, y: 0.9), bottomLeft: CGPoint(x: 0.2, y: 0.9))

    private func moved(_ by: CGFloat) -> Quad { page.map { CGPoint(x: $0.x + by, y: $0.y) } }

    /// Ten pictures a second; returns when a shot was taken.
    private func run(_ t: inout Tracker, seconds: ClosedRange<Double>, quality: Quality = .unknown, _ quad: (Double) -> Quad?) -> [Double] {
        stride(from: seconds.lowerBound, to: seconds.upperBound, by: 0.1).filter { time in
            let shoot = t.see(quad(time), quality: quality, aspect: 0.75, at: time).shoot
            if shoot { t.didShoot() }
            return shoot
        }
    }

    @Test func shootsOnceWhenHeldStill() {
        var t = Tracker()
        #expect(run(&t, seconds: 0...1) { moved($0 * 0.3) }.isEmpty)
        #expect(run(&t, seconds: 1...6) { moved(0.3 + ($0 * 10).truncatingRemainder(dividingBy: 2) * 0.004) }.count == 1)
        // the next page: the first goes away, another one comes
        #expect(run(&t, seconds: 6...7) { _ in nil }.isEmpty)
        #expect(run(&t, seconds: 7...9) { _ in page }.count == 1)
        // or it lies exactly where the one before was
        var shots = 0
        for time in stride(from: 9.0, to: 11, by: 0.1) {
            if t.see(page, quality: .unknown, aspect: 0.75, isNew: shots == 0, at: time).shoot {
                shots += 1
                t.didShoot()
            }
        }
        #expect(shots == 1)
    }

    @Test func waitsForAGoodPicture() {
        var t = Tracker()
        let blurred = Quality(sharpness: 0.2, light: 0.8, glare: 0), dark = Quality(sharpness: 0.5, light: 0.1, glare: 0)
        #expect(run(&t, seconds: 0...2, quality: blurred) { _ in page }.isEmpty)
        #expect(t.see(page, quality: blurred, aspect: 0.75, at: 2.1).hint == .still)
        _ = run(&t, seconds: 2.2...5, quality: dark) { _ in page }
        #expect(t.see(page, quality: dark, aspect: 0.75, at: 5.1).hint == .light)
        #expect(t.see(page, quality: .unknown, aspect: 0.75, at: 5.2).hint == nil)
        // what only seems blurred is not waited for forever
        t.forget()
        #expect(run(&t, seconds: 6...10, quality: blurred) { _ in page }.count == 1)
    }

    @Test func aLongReceiptIsTakenInParts() {
        let cut = Quad(topLeft: CGPoint(x: 0.2, y: 0), topRight: CGPoint(x: 0.8, y: 0), bottomRight: CGPoint(x: 0.8, y: 1), bottomLeft: CGPoint(x: 0.2, y: 1))
        var t = Tracker()
        // first time to move away is given, then the first part is taken
        let first = run(&t, seconds: 0...3) { _ in cut }
        #expect(first.count == 1 && first[0] > Tracker.holdCut)
        // the outline stays the same while the phone moves down; taken only after enough has gone by, and held still
        var shots: [Double] = []
        for time in stride(from: 3.0, to: 8, by: 0.1) {
            let moved = min(0.6, CGFloat(time - 3) * 0.2)
            let v = t.see(cut, quality: .unknown, aspect: 0.75, goal: .part(moved: moved), at: time)
            if v.shoot {
                shots.append(time)
                break
            }
        }
        #expect(shots.count == 1 && shots[0] > 6)
        _ = t.see(cut, quality: .unknown, aspect: 0.75, goal: .part(moved: nil), at: 8)
        #expect(t.see(cut, quality: .unknown, aspect: 0.75, goal: .part(moved: nil), at: 9).hint == .back)
    }
}
