import CoreImage
import Vision

/// Finds the page in a picture.
public struct PageFinder: Sendable {
    public init() {}

    public func find(in buffer: CVPixelBuffer, orientation: CGImagePropertyOrientation = .up) async -> Quad? {
        await find(ImageRequestHandler(buffer, orientation: orientation), CIImage(cvPixelBuffer: buffer).oriented(orientation), aspect: {
            let (w, h) = (CGFloat(CVPixelBufferGetWidth(buffer)), CGFloat(CVPixelBufferGetHeight(buffer)))
            return orientation.isSideways ? h / w : w / h
        }())
    }

    private static let patience = Patience(limit: 6)

    /// `exact`: for a shot, where there is time to look for the edges themselves.
    public func find(in image: CIImage, exact: Bool = false) async -> Quad? {
        // a shot without corners can still be cut by hand; one that never comes is lost
        let found = await Self.patience.wait { await find(ImageRequestHandler(image), image, aspect: image.extent.width / image.extent.height) } ?? nil
        guard exact, let found else { return found }
        return EdgeFit.refine(found, in: image)
    }

    /// For a shot of something that was seen before: at the same place, unless the page is found on the shot itself.
    public func find(in image: CIImage, near expected: Quad?) async -> Quad? {
        if let found = await find(in: image, exact: true) { return found }
        return expected.map { EdgeFit.refine($0, in: image) }
    }

    private func find(_ handler: ImageRequestHandler, _ image: CIImage, aspect: CGFloat) async -> Quad? {
        #if !targetEnvironment(simulator) // has the request but not the model, and answers at random
        if let page = try? await handler.perform(DetectDocumentSegmentationRequest()), page.confidence > 0.5 {
            let q = Quad(page)
            if q.isPlausible(aspect: aspect) { return q }
        }
        #endif
        var boxes = DetectRectanglesRequest()
        boxes.minimumAspectRatio = 0.1
        boxes.maximumAspectRatio = 1
        boxes.minimumSize = 0.2
        boxes.quadratureToleranceDegrees = 30
        boxes.minimumConfidence = 0.6
        boxes.maximumObservations = 8
        let all = (try? await handler.perform(boxes)) ?? []
        guard !all.isEmpty, let g = Gray(image, longest: 400) else { return nil }
        // a table has rectangles too: paper is the one that is brighter than what is around it
        return all.map { Quad($0) }.filter { $0.isPlausible(aspect: aspect) }
            .map { ($0, EdgeFit.contrast($0, in: g) * Float($0.area.squareRoot())) }
            .filter { $0.1 > 0.03 }
            .max { $0.1 < $1.1 }?.0
    }
}

extension CGImagePropertyOrientation {
    var isSideways: Bool { [.left, .right, .leftMirrored, .rightMirrored].contains(self) }
}

private extension Quad {
    /// Vision counts from the bottom left and names the corners by how they lie in the picture.
    init(_ o: some QuadrilateralProviding) {
        let flip = { (p: NormalizedPoint) in CGPoint(x: min(1, max(0, p.x)), y: min(1, max(0, 1 - p.y))) }
        self.init(topLeft: flip(o.topLeft), topRight: flip(o.topRight), bottomRight: flip(o.bottomRight), bottomLeft: flip(o.bottomLeft))
    }
}

/// Moves the sides of a roughly right quad onto the edges of the paper: along every side the strongest step across it is
/// looked for, and a line laid through the places that agree.
enum EdgeFit {
    static func refine(_ q: Quad, in image: CIImage) -> Quad {
        guard let g = Gray(image, longest: 900) else { return q }
        let size = CGSize(width: g.width, height: g.height)
        let c = q.scaled(to: size).corners
        let reach = Int(max(size.width, size.height) * 0.022)
        let found = (0..<4).map { side(from: c[$0], to: c[($0 + 1) % 4], reach: reach, in: g) }
        if let cut = cut(c, found, size) { return cut.isPlausible(aspect: size.width / size.height) ? cut : q }
        let sides = (0..<4).map { found[$0] ?? straight(c[$0], c[($0 + 1) % 4]) }
        var out = c
        for i in 0..<4 {
            // the corner lies where the side before it and the side after it meet
            if let p = meet(sides[(i + 3) % 4], sides[i]), hypot(p.x - c[i].x, p.y - c[i].y) < CGFloat(reach) * 2 { out[i] = p }
        }
        var fitted = q
        fitted.corners = out.map { CGPoint(x: min(1, max(0, $0.x / size.width)), y: min(1, max(0, $0.y / size.height))) }
        return fitted.isPlausible(aspect: size.width / size.height) ? fitted : q
    }

    /// How much brighter it is inside, at the side where the difference is smallest.
    static func contrast(_ q: Quad, in g: Gray) -> Float {
        let c = q.scaled(to: CGSize(width: g.width, height: g.height)).corners
        return (0..<4).compactMap { i -> Float? in
            let (a, b) = (c[i], c[(i + 1) % 4])
            let l = max(1, hypot(b.x - a.x, b.y - a.y))
            let inward = CGVector(dx: -(b.y - a.y) / l, dy: (b.x - a.x) / l)
            var (sum, n) = (Float(0), Float(0))
            for k in 1..<16 {
                let p = CGPoint(x: a.x + (b.x - a.x) * CGFloat(k) / 16, y: a.y + (b.y - a.y) * CGFloat(k) / 16)
                let (inside, outside) = (CGPoint(x: p.x + inward.dx * 5, y: p.y + inward.dy * 5), CGPoint(x: p.x - inward.dx * 5, y: p.y - inward.dy * 5))
                guard [inside, outside].allSatisfy({ $0.x >= 0 && $0.y >= 0 && Int($0.x) < g.width && Int($0.y) < g.height }) else { continue }
                sum += g[Int(inside.x), Int(inside.y)] - g[Int(outside.x), Int(outside.y)]
                n += 1
            }
            // a side on the border of the picture has no outside
            return n > 7 ? sum / n : nil
        }.min() ?? 0
    }

    private typealias Line = (at: CGPoint, along: CGVector)

    private static func straight(_ a: CGPoint, _ b: CGPoint) -> Line {
        let l = max(hypot(b.x - a.x, b.y - a.y), 0.001)
        return (a, CGVector(dx: (b.x - a.x) / l, dy: (b.y - a.y) / l))
    }

    /// A long receipt goes on beyond the picture. There the border of the picture says nothing about how the paper lies:
    /// it is cut at a right angle to its two sides instead, as far out as both can be seen.
    private static func cut(_ c: [CGPoint], _ sides: [Line?], _ size: CGSize) -> Quad? {
        // what looks like an edge so close to the border is a line of print
        let margin = size.height * 0.02
        let (top, bottom) = (max(c[0].y, c[1].y) < margin, min(c[2].y, c[3].y) > size.height - margin)
        guard top || bottom, let right = sides[1], let left = sides[3] else { return nil }
        // the sides run clockwise, the left one upwards
        let (dx, dy) = (right.along.dx - left.along.dx, right.along.dy - left.along.dy)
        let l = hypot(dx, dy)
        guard l > 1, dy > 0 else { return nil }
        let (down, across) = (CGVector(dx: dx / l, dy: dy / l), CGVector(dx: dy / l, dy: -dx / l))
        func end(at y: CGFloat, _ isBetter: (CGFloat, CGFloat) -> Bool) -> Line? {
            let border: Line = (CGPoint(x: 0, y: y), CGVector(dx: 1, dy: 0))
            guard let a = meet(left, border), let b = meet(right, border) else { return nil }
            let inner = isBetter(a.x * down.dx + a.y * down.dy, b.x * down.dx + b.y * down.dy) ? a : b
            return (inner, across)
        }
        guard let first = top ? end(at: 0, >) : sides[0] ?? straight(c[0], c[1]),
              let last = bottom ? end(at: size.height, <) : sides[2] ?? straight(c[2], c[3]),
              let tl = meet(left, first), let tr = meet(right, first), let br = meet(right, last), let bl = meet(left, last)
        else { return nil }
        return Quad(topLeft: tl, topRight: tr, bottomRight: br, bottomLeft: bl).map {
            CGPoint(x: min(1, max(0, $0.x / size.width)), y: min(1, max(0, $0.y / size.height)))
        }
    }

    private static func side(from a: CGPoint, to b: CGPoint, reach: Int, in g: Gray) -> Line? {
        let length = hypot(b.x - a.x, b.y - a.y)
        let along = CGVector(dx: (b.x - a.x) / length, dy: (b.y - a.y) / length)
        // the corners run clockwise, so the inside is on the right hand
        let inward = CGVector(dx: -along.dy, dy: along.dx)
        func value(_ x: CGFloat, _ y: CGFloat) -> Float? {
            let (i, j) = (Int(x), Int(y))
            guard i >= 0, j >= 0, i < g.width, j < g.height else { return nil }
            return g[i, j]
        }
        var hits: [CGPoint] = []
        for k in 1..<24 {
            let t = length * (0.04 + 0.92 * CGFloat(k) / 24)
            let p = CGPoint(x: a.x + along.dx * t, y: a.y + along.dy * t)
            var best: (step: Float, at: Int) = (0.05, .max)
            for d in -reach...reach {
                func mean(_ range: ClosedRange<Int>) -> Float? {
                    var sum = Float(0)
                    for r in range {
                        guard let v = value(p.x + inward.dx * CGFloat(d + r), p.y + inward.dy * CGFloat(d + r)) else { return nil }
                        sum += v
                    }
                    return sum / Float(range.count)
                }
                // paper is brighter than what it lies on, or at least different
                guard let inside = mean(1...3), let outside = mean(-3 ... -1) else { continue }
                let step = inside > outside ? inside - outside : (outside - inside) * 0.5
                if step > best.step { best = (step, d) }
            }
            if best.at != .max { hits.append(CGPoint(x: p.x + inward.dx * CGFloat(best.at), y: p.y + inward.dy * CGFloat(best.at))) }
        }
        return fit(hits)
    }

    /// A line through most of the points; single ones far off, such as a shadow or a finger, do not count.
    private static func fit(_ p: [CGPoint]) -> Line? {
        guard p.count >= 10 else { return nil }
        var best: (count: Int, line: Line) = (0, (p[0], CGVector(dx: 1, dy: 0)))
        for i in p.indices {
            for j in p.indices where j > i + p.count / 3 {
                let l = hypot(p[j].x - p[i].x, p[j].y - p[i].y)
                guard l > 1 else { continue }
                let line: Line = (p[i], CGVector(dx: (p[j].x - p[i].x) / l, dy: (p[j].y - p[i].y) / l))
                let n = p.count { off($0, line) < 1.6 }
                if n > best.count { best = (n, line) }
            }
        }
        guard best.count * 2 >= p.count else { return nil }
        // least squares through those that agree
        let on = p.filter { off($0, best.line) < 1.6 }
        let n = CGFloat(on.count)
        let m = CGPoint(x: on.reduce(0) { $0 + $1.x } / n, y: on.reduce(0) { $0 + $1.y } / n)
        var (xx, xy, yy) = (CGFloat(0), CGFloat(0), CGFloat(0))
        for q in on {
            xx += (q.x - m.x) * (q.x - m.x)
            xy += (q.x - m.x) * (q.y - m.y)
            yy += (q.y - m.y) * (q.y - m.y)
        }
        let angle = 0.5 * atan2(2 * xy, xx - yy)
        return (m, CGVector(dx: cos(angle), dy: sin(angle)))
    }

    private static func off(_ p: CGPoint, _ l: Line) -> CGFloat {
        abs((p.x - l.at.x) * l.along.dy - (p.y - l.at.y) * l.along.dx)
    }

    private static func meet(_ a: Line, _ b: Line) -> CGPoint? {
        let d = a.along.dx * b.along.dy - a.along.dy * b.along.dx
        guard abs(d) > 0.2 else { return nil }
        let t = ((b.at.x - a.at.x) * b.along.dy - (b.at.y - a.at.y) * b.along.dx) / d
        return CGPoint(x: a.at.x + a.along.dx * t, y: a.at.y + a.along.dy * t)
    }
}
