import CoreImage

/// What can be wrong with a picture of a page.
public struct Quality: Sendable, Equatable {
    /// How abrupt edges are: about 0.33 and less is blurred, whatever is on the page.
    public var sharpness: Float
    /// Brightness of the paper, 0 to 1.
    public var light: Float
    /// Share of the page that is washed out by a lamp.
    public var glare: Float

    public var isSharp: Bool { sharpness > Self.sharp }
    public var isDark: Bool { light < 0.28 }
    public var hasGlare: Bool { glare > 0.012 }

    static let sharp: Float = 0.34

    public static let unknown = Quality(sharpness: 1, light: 1, glare: 0)

    /// `page`: only the page itself, already straightened.
    public init?(page: CIImage) {
        guard let g = Gray(page, longest: 1100), g.width > 20, g.height > 20 else { return nil }
        self.init(g)
    }

    public init(sharpness: Float, light: Float, glare: Float) {
        (self.sharpness, self.light, self.glare) = (sharpness, light, glare)
    }

    init(_ g: Gray) {
        light = g.level(0.8)
        sharpness = Self.sharpness(g, light: light)
        glare = Self.glare(g)
    }

    /// How much of an edge happens from one pixel to the next: in a blurred picture the same step takes several.
    /// Measured only where there are edges, so that empty paper and faint print do not count as blurred.
    private static func sharpness(_ g: Gray, light: Float) -> Float {
        let (w, h) = (g.width, g.height)
        // printing is clearly darker than paper; what differs less is noise and creases
        let step = max(0.06, light * 0.16)
        var found: [Float] = []
        for y in stride(from: 4, to: h - 4, by: 2) {
            for x in 4..<(w - 4) {
                for d in [1, w] {
                    let i = y * w + x
                    let one = abs(g.px[i + d] - g.px[i])
                    guard one > step * 0.3 else { continue }
                    // the steepest place of this edge
                    guard one >= abs(g.px[i + 2 * d] - g.px[i + d]), one > abs(g.px[i] - g.px[i - d]) else { continue }
                    var (low, high) = (min(g.px[i], g.px[i + d]), max(g.px[i], g.px[i + d]))
                    for k in -2...3 {
                        low = min(low, g.px[i + k * d])
                        high = max(high, g.px[i + k * d])
                    }
                    if high - low > step { found.append(one / (high - low)) }
                }
            }
        }
        // hardly anything printed: nothing to be blurred
        guard found.count > 60 else { return 1 }
        found.sort()
        return found[found.count * 3 / 4]
    }

    /// Spots that are clearly brighter than the paper around them and without any print.
    private static func glare(_ g: Gray) -> Float {
        let paper = g.level(0.6)
        // on paper that is itself almost white a lamp cannot be told apart, and does no harm that could be seen
        guard paper < 0.9 else { return 0 }
        let tile = max(6, min(g.width, g.height) / 36)
        let (w, h) = (g.width / tile, g.height / tile)
        var hit = 0
        for ty in 0..<h {
            for tx in 0..<w {
                var (sum, low) = (Float(0), Float(1))
                for y in ty * tile..<(ty + 1) * tile {
                    for x in tx * tile..<(tx + 1) * tile {
                        sum += g[x, y]
                        low = min(low, g[x, y])
                    }
                }
                let mean = sum / Float(tile * tile)
                if mean > 0.965, low > 0.9, mean > paper + 0.07 { hit += 1 }
            }
        }
        return Float(hit) / Float(max(1, w * h))
    }
}
