import CoreImage

/// Where a receipt goes on beyond the picture, its ends cannot tell how it is tilted. Its lines of print can.
enum Level {
    /// Straightens the page so that the print runs level, at the top and at the bottom.
    static func level(_ page: CIImage) -> CIImage {
        // strongly tilted print is measured better once it lies roughly level
        once(once(page))
    }

    private static func once(_ page: CIImage) -> CIImage {
        guard let ink = Ink(page, width: 240)?.withoutBlocks, ink.height > 80 else { return page }
        // seen at an angle every line is tilted a little differently, evenly from the top to the bottom
        let bands = 5
        let found = (0..<bands).compactMap { i -> (at: CGFloat, slope: CGFloat)? in
            let rows = ink.height * i / bands..<ink.height * (i + 1) / bands
            return slope(ink, rows: rows).map { ((CGFloat(i) + 0.5) / CGFloat(bands), $0) }
        }
        guard !found.isEmpty else { return page }
        let n = CGFloat(found.count)
        let (at, mean) = (found.reduce(0) { $0 + $1.at } / n, found.reduce(0) { $0 + $1.slope } / n)
        let spread = found.reduce(0) { $0 + ($1.at - at) * ($1.at - at) }
        let change = spread > 0 ? found.reduce(0) { $0 + ($1.at - at) * ($1.slope - mean) } / spread : 0
        // rise per width at the two ends
        let (top, bottom) = (mean - at * change, mean + (1 - at) * change)
        guard max(abs(top), abs(bottom)) > 0.002, max(abs(top), abs(bottom)) < 0.15 else { return page }
        let (w, h) = (page.extent.width, page.extent.height)
        // nothing that can be seen is cut off more than needed: the ends turn around the corner that is further in
        let q = Quad(
            topLeft: CGPoint(x: 0, y: max(0, -top * w) / h), topRight: CGPoint(x: 1, y: max(0, top * w) / h),
            bottomRight: CGPoint(x: 1, y: 1 + min(0, bottom * w) / h), bottomLeft: CGPoint(x: 0, y: 1 + min(0, -bottom * w) / h))
        return PageMaker.straighten(page, q)
    }

    /// How much the lines fall from left to right, per width: at the right slope print and gaps are told apart best.
    private static func slope(_ ink: Ink, rows: Range<Int>) -> CGFloat? {
        let steps = -18...18
        let unit = 0.005
        let scores = steps.map { step -> Float in
            let by = Double(step) * unit
            var sums = [Float](repeating: 0, count: rows.count)
            for x in 0..<ink.width {
                let d = (Double(x) - Double(ink.width) / 2) * by
                // these weights blur every slope alike; otherwise not moving the rows at all would always look sharpest
                let near = d.rounded()
                let t = Float(d - near)
                let (l, m, r) = ((0.5 - t) * (0.5 - t) / 2, 0.75 - t * t, (0.5 + t) * (0.5 + t) / 2)
                for y in rows {
                    let i = (y + Int(near)) * ink.width + x
                    guard i >= ink.width, i + ink.width < ink.px.count else { continue }
                    sums[y - rows.lowerBound] += ink.px[i - ink.width] * l + ink.px[i] * m + ink.px[i + ink.width] * r
                }
            }
            return zip(sums, sums.dropFirst()).reduce(0) { $0 + ($1.0 - $1.1) * ($1.0 - $1.1) }
        }
        let best = scores.indices.max { scores[$0] < scores[$1] }!
        let mean = scores.reduce(0, +) / Float(scores.count)
        guard mean > 0, scores[best] > mean * 1.25, best > 0, best < scores.count - 1 else { return nil }
        // between the steps
        let (l, m, r) = (scores[best - 1], scores[best], scores[best + 1])
        let off = Double((l - r) / (2 * (l - 2 * m + r)))
        return CGFloat((Double(steps.lowerBound + best) + (off.isFinite ? off : 0)) * unit)
    }
}

private extension Ink {
    /// Without codes and logos: a square block hides how the lines around it lie. Lines of print have gaps between them.
    var withoutBlocks: Ink {
        var out = self
        let columns = width / 3..<width - width / 3
        var start: Int?
        for y in 0...height {
            let isInk = y < height && columns.contains { px[y * width + $0] > 0.1 }
            if isInk {
                start = start ?? y
            } else if let first = start {
                if y - first > width / 7 {
                    for row in first..<y {
                        for x in 0..<width { out.px[row * width + x] = 0 }
                    }
                }
                start = nil
            }
        }
        return out
    }
}
