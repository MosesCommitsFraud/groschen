import Accelerate
import CoreImage

/// Puts a receipt together that was too long for one shot. The parts are pages already: straight, clean and with the
/// sides of the paper on their sides. Only joined where it is certain; otherwise they stay several pages, because a line
/// that is there twice or missing would be worse than that.
public enum Stitcher {
    /// How the next part lies on the one before, both brought to the same width. In widths of the paper.
    public struct Fit: Sendable, Equatable {
        /// Where the next part begins.
        public var top: CGFloat
        public var shift: CGFloat
        /// How much the next part has to be stretched in height.
        public var stretch: CGFloat
        /// 1 = the same picture.
        public var likeness: Float
        /// How much better this is than the best other place.
        public var lead: Float

        public var isCertain: Bool { likeness > 0.58 && lead > 0.15 }
    }

    /// All parts as one page, or nil if one of them does not clearly follow the one before.
    public static func join(_ parts: [CIImage]) -> CIImage? {
        // at the sides a little of the table may be left, which would become a line beside the next part
        let parts = parts.map { part in
            let inner = part.cropped(to: part.extent.insetBy(dx: (part.extent.width * 0.006).rounded(.up), dy: 0))
            return inner.transformed(by: CGAffineTransform(translationX: -inner.extent.minX, y: -inner.extent.minY))
        }
        guard var whole = parts.first else { return nil }
        for part in parts.dropFirst() {
            // what overlaps is at the end
            let tail = min(whole.extent.height, whole.extent.width * 4)
            let end = whole.cropped(to: CGRect(x: 0, y: 0, width: whole.extent.width, height: tail))
            guard var fit = fit(end, part), fit.isCertain else { return nil }
            fit.top += (whole.extent.height - tail) / whole.extent.width
            whole = lay(part, under: whole, fit)
        }
        return whole
    }

    public static func fit(_ upper: CIImage, _ lower: CIImage) -> Fit? {
        guard let a = Ink(upper, width: 96), let b = Ink(lower, width: 96) else { return nil }
        // first roughly everywhere, then finely around the best place
        var all: [(top: Int, fit: Fit)] = []
        for stretch in stride(from: 0.94, through: 1.061, by: 0.02) {
            let b = b.stretched(stretch)
            let first = max(0, a.height - b.height)
            let least = a.width * 2 / 5
            guard a.height - least > first else { continue }
            for top in first...(a.height - least) {
                var best = Fit(top: 0, shift: 0, stretch: stretch, likeness: -1, lead: 0)
                for shift in -2...2 {
                    let l = a.likeness(b, top: top, shift: shift)
                    if l > best.likeness { (best.top, best.shift, best.likeness) = (CGFloat(top) / CGFloat(a.width), CGFloat(shift) / CGFloat(a.width), l) }
                }
                all.append((top, best))
            }
        }
        guard let rough = all.max(by: { $0.fit.likeness < $1.fit.likeness }), rough.fit.likeness > 0.35 else { return nil }
        // lines of a list look alike: another place nearly as good means that nobody can tell
        let other = all.filter { abs($0.top - rough.top) > 5 }.map(\.fit.likeness).max() ?? 0

        guard let fa = Ink(upper, width: 320), let fb = Ink(lower, width: 320) else { return nil }
        let w = CGFloat(fa.width)
        var best = rough.fit
        best.likeness = -1
        for stretch in stride(from: rough.fit.stretch - 0.02, through: rough.fit.stretch + 0.021, by: 0.005) {
            let fb = fb.stretched(stretch)
            let (top, shift) = (Int((rough.fit.top * w).rounded()), Int((rough.fit.shift * w).rounded()))
            for t in max(0, top - 6)...(top + 6) {
                for s in (shift - 4)...(shift + 4) {
                    let l = fa.likeness(fb, top: t, shift: s)
                    if l > best.likeness { best = Fit(top: CGFloat(t) / w, shift: CGFloat(s) / w, stretch: stretch, likeness: l, lead: 0) }
                }
            }
        }
        // paper is never quite flat: how certain it is shows better in the rough picture, where a hair's breadth does not count
        (best.likeness, best.lead) = (rough.fit.likeness, rough.fit.likeness - other)
        return best
    }

    /// Whether two pictures show the same page. Both straight and clean.
    public static func isSame(_ a: CIImage, _ b: CIImage) -> Bool { likeness(a, b) > 0.67 }

    static func likeness(_ a: CIImage, _ b: CIImage) -> Float {
        guard let a = Ink(a, width: 96), let b = Ink(b, width: 96) else { return 0 }
        let (ha, hb) = (CGFloat(a.height), CGFloat(b.height))
        guard max(ha, hb) / min(ha, hb) < 1.15 else { return 0 }
        let fitted = b.stretched(ha / hb)
        var best: Float = 0
        for top in 0...3 {
            for shift in -2...2 { best = max(best, a.likeness(fitted, top: top, shift: shift), fitted.likeness(a, top: top, shift: shift)) }
        }
        return best
    }

    private static func lay(_ part: CIImage, under whole: CIImage, _ fit: Fit) -> CIImage {
        let (w, h) = (whole.extent.width, whole.extent.height)
        let scale = w / part.extent.width
        let size = CGSize(width: w, height: part.extent.height * scale * fit.stretch)
        let total = (fit.top * w + size.height).rounded()
        // both counted from the top: where the next part begins, and where one goes over into the other
        let top = fit.top * w
        let seam = self.seam(whole, from: top, to: min(h, top + size.height))
        // Core Image counts from the bottom
        let upper = whole.transformed(by: CGAffineTransform(translationX: 0, y: total - h)).cropped(to: CGRect(x: 0, y: total - seam, width: w, height: seam))
        let lower = part
            .clampedToExtent()
            .transformed(by: CGAffineTransform(scaleX: scale, y: scale * fit.stretch))
            .transformed(by: CGAffineTransform(translationX: fit.shift * w, y: total - top - size.height))
            .cropped(to: CGRect(x: 0, y: 0, width: w, height: total - seam))
        return upper.composited(over: lower).cropped(to: CGRect(x: 0, y: 0, width: w, height: total))
    }

    /// The emptiest place in what overlaps, near its middle: no line of print is cut through.
    private static func seam(_ whole: CIImage, from top: CGFloat, to bottom: CGFloat) -> CGFloat {
        let middle = ((top + bottom) / 2).rounded()
        guard let ink = Ink(whole, width: 320) else { return middle }
        let scale = whole.extent.width / CGFloat(ink.width)
        let rows = ink.rows
        let (a, b) = (Int((top + (bottom - top) * 0.2) / scale), Int((top + (bottom - top) * 0.8) / scale))
        guard a + 4 < b, b < rows.count - 2 else { return middle }
        let centre = (a + b) / 2
        let best = (a...b).min { x, y in
            func cost(_ i: Int) -> Float { rows[max(0, i - 2)...min(rows.count - 1, i + 2)].reduce(0, +) + Float(abs(i - centre)) * 0.002 }
            return cost(x) < cost(y)
        }
        return (CGFloat(best ?? centre) * scale).rounded()
    }
}

/// How dark the print is against the paper, without the paper itself.
struct Ink: Sendable {
    let width: Int
    let height: Int
    var px: [Float]

    init(width: Int, height: Int, px: [Float]) {
        (self.width, self.height, self.px) = (width, height, px)
    }

    init?(_ page: CIImage, width: Int) {
        guard let g = Gray(page, scale: CGFloat(width) / page.extent.width), g.width == width || g.width == width - 1 || g.width == width + 1 else { return nil }
        let paper = g.level(0.7)
        (self.width, height) = (g.width, g.height)
        px = g.px.map { max(0, paper - $0 - 0.06) }
        // the edges of the paper are everywhere and say nothing about the place
        let edge = max(1, width / 24)
        for y in 0..<height {
            for x in 0..<edge {
                px[y * g.width + x] = 0
                px[y * g.width + g.width - 1 - x] = 0
            }
        }
    }

    /// Print in every row, 0 to 1.
    var rows: [Float] {
        (0..<height).map { y in px[(y * width)..<((y + 1) * width)].reduce(0, +) / Float(width) }
    }

    func stretched(_ by: CGFloat) -> Ink {
        guard abs(by - 1) > 0.001 else { return self }
        let h = Int((CGFloat(height) * by).rounded())
        var out = [Float](repeating: 0, count: h * width)
        for y in 0..<h {
            let at = (CGFloat(y) + 0.5) / by - 0.5
            let (i, f) = (max(0, min(height - 1, Int(at.rounded(.down)))), Float(max(0, at - at.rounded(.down))))
            let j = min(height - 1, i + 1)
            for x in 0..<width { out[y * width + x] = px[i * width + x] * (1 - f) + px[j * width + x] * f }
        }
        return Ink(width: width, height: h, px: out)
    }

    /// Correlation of what lies on top of each other, -1 to 1. Hardly any print there: 0, for nothing can be said.
    func likeness(_ other: Ink, top: Int, shift: Int) -> Float {
        let rows = min(height - top, other.height)
        guard rows > 0, width == other.width else { return 0 }
        let (x0, x1) = (max(0, shift), min(width, width + shift))
        var (sa, sb, saa, sbb, sab) = (Float(0), Float(0), Float(0), Float(0), Float(0))
        px.withUnsafeBufferPointer { a in
            other.px.withUnsafeBufferPointer { b in
                let n = vDSP_Length(x1 - x0)
                for y in 0..<rows {
                    let (ra, rb) = (a.baseAddress! + (top + y) * width + x0, b.baseAddress! + y * width - shift + x0)
                    var v = Float(0)
                    vDSP_sve(ra, 1, &v, n)
                    sa += v
                    vDSP_sve(rb, 1, &v, n)
                    sb += v
                    vDSP_svesq(ra, 1, &v, n)
                    saa += v
                    vDSP_svesq(rb, 1, &v, n)
                    sbb += v
                    vDSP_dotpr(ra, 1, rb, 1, &v, n)
                    sab += v
                }
            }
        }
        let n = Float(rows * (x1 - x0))
        // print on one side only, or none at all
        guard sa / n > 0.006, sb / n > 0.006 else { return 0 }
        let (va, vb) = (saa - sa * sa / n, sbb - sb * sb / n)
        guard va > 0, vb > 0 else { return 0 }
        return (sab - sa * sb / n) / (va * vb).squareRoot()
    }
}
