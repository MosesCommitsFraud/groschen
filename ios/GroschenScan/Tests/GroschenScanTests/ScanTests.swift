import CoreGraphics
import CoreImage
import Foundation
import GroschenStage
import ImageIO
import Testing
import UniformTypeIdentifiers
@testable import GroschenScan

private let samples = URL(filePath: #filePath).appending(path: "../../../../../crates/samples/files").standardized

/// What is really on them: total, and everything else an amount was read for.
let truth: [(name: String, total: String, more: [String])] = [
    ("taxi", "23,50", ["12.01.2027", "1,54"]),
    ("restaurant", "105,00", ["13.01.2027", "97,70", "7,30", "43,80", "24,50", "15,29", "2,91", "74,30", "5,20"]),
    ("baeckerei", "9,20", ["14.01.2027", "2,20", "3,40", "3,60", "0,57", "0,37"]),
    ("tankstelle", "76,76", ["15.01.2027", "71,77", "4,99", "64,50", "12,26"]),
    ("hotel", "252,00", ["15.01.2027", "196,00", "32,00", "24,00", "213,08", "14,92"]),
    ("bahn", "118,80", ["08.01.2027", "7,77", "111,03"]),
    ("buero", "43,45", ["05.01.2027", "27,49", "6,99", "8,97", "36,51"]),
    ("schweiz", "34.80", ["20.01.2027", "24.50", "5.50", "4.80", "2.61"]),
    ("parken", "18,00", ["12.01.2027", "2,87"]),
]

func paper(_ name: String) throws -> CGImage {
    try #require(Stage.paper(samples.appending(path: "\(name).jpg")))
}

/// Keeps pictures to look at when asked to: GROSCHEN_LOOK=/some/folder swift test
func look(_ image: CGImage?, _ name: String) {
    guard let folder = ProcessInfo.processInfo.environment["GROSCHEN_LOOK"], let image, let data = PageMaker.jpeg(image) else { return }
    try? data.write(to: URL(filePath: folder).appending(path: "\(name).jpg"))
}

@Suite(.serialized) struct ScanTests {
    @Test(arguments: truth.map(\.name)) func wholeWay(_ name: String) async throws {
        let expected = try #require(truth.first { $0.name == name })
        let paper = try paper(name)
        var stage = Stage()
        stage.lay(paper)
        let shot = try #require(stage.shoot(paper))
        look(shot, "\(name)-1-shot")
        let image = CIImage(cgImage: shot)

        let quad = try #require(await PageFinder().find(in: image, exact: true))
        #expect(quad.distance(to: stage.quad) < 0.012, "corners are off by \(quad.distance(to: stage.quad))")

        let straight = PageMaker.straighten(image, quad)
        let quality = try #require(Quality(page: straight))
        #expect(quality.isSharp && !quality.isDark && !quality.hasGlare, "\(quality)")
        let page = try #require(PageMaker.render(PageMaker.page(image, quad)))
        look(page, "\(name)-2-page")

        // the shadow is gone: paper is equally bright at the top and at the bottom
        let g = try #require(Gray(CIImage(cgImage: page), longest: 400))
        let half = g.px.count / 2
        let (top, bottom) = (Gray(width: g.width, height: g.height / 2, px: Array(g.px[..<half])), Gray(width: g.width, height: g.height / 2, px: Array(g.px[half...])))
        #expect(abs(top.level(0.7) - bottom.level(0.7)) < 0.05 && top.level(0.7) > 0.88)

        guard Reading.isPossible else { return }
        let read = await TextReader.read(page)
        for value in [expected.total] + expected.more {
            #expect(read.text.contains(value), "\(value) is missing in:\n\(read.text)")
        }
        #expect(read.codes.count == (["restaurant", "baeckerei"].contains(name) ? 1 : 0))
    }

    @Test(.enabled(if: Reading.isPossible)) func amountsStayInTheirLine() async throws {
        let read = await TextReader.read(try paper("tankstelle"))
        #expect(read.text.split(separator: "\n").contains { $0.hasPrefix("GESAMT EUR") && $0.hasSuffix("76,76") }, "\(read.text)")
    }

    @Test(arguments: [0.0, 1, 2, 3, 4.5]) func blurIsNoticed(_ blur: Double) async throws {
        for name in ["taxi", "hotel", "restaurant"] {
            let paper = try paper(name)
            var stage = Stage()
            stage.lay(paper)
            stage.blur = blur
            let shot = CIImage(cgImage: try #require(stage.shoot(paper)))
            let quality = try #require(Quality(page: PageMaker.straighten(shot, stage.quad)))
            if blur == 0 { #expect(quality.isSharp) }
            if blur >= 3 { #expect(!quality.isSharp) }
        }
    }

    @Test func darkAndGlareAreNoticed() async throws {
        let paper = try paper("tankstelle")
        var stage = Stage()
        stage.lay(paper)
        stage.light = 0.2
        var shot = CIImage(cgImage: try #require(stage.shoot(paper)))
        #expect(try #require(Quality(page: PageMaker.straighten(shot, stage.quad))).isDark)
        stage.light = 0.8
        stage.glare = CGPoint(x: 0.55, y: 0.5)
        shot = CIImage(cgImage: try #require(stage.shoot(paper)))
        let q = try #require(Quality(page: PageMaker.straighten(shot, stage.quad)))
        #expect(q.hasGlare && !q.isDark, "\(q)")
    }

    @Test func nothingIsFoundOnAnEmptyTable() async throws {
        var stage = Stage()
        stage.quad = Quad(topLeft: CGPoint(x: 2, y: 2), topRight: CGPoint(x: 2.5, y: 2), bottomRight: CGPoint(x: 2.5, y: 2.5), bottomLeft: CGPoint(x: 2, y: 2.5))
        let shot = CIImage(cgImage: try #require(stage.shoot(try paper("taxi"))))
        look(PageMaker.render(shot), "empty")
        let found = await PageFinder().find(in: shot)
        #expect(found == nil)
    }
}
