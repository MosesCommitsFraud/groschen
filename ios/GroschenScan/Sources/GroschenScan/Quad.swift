import CoreGraphics

/// The four corners of a page in a picture, 0 to 1, from the top left.
public struct Quad: Sendable, Equatable {
    public var topLeft: CGPoint
    public var topRight: CGPoint
    public var bottomRight: CGPoint
    public var bottomLeft: CGPoint

    public init(topLeft: CGPoint, topRight: CGPoint, bottomRight: CGPoint, bottomLeft: CGPoint) {
        (self.topLeft, self.topRight, self.bottomRight, self.bottomLeft) = (topLeft, topRight, bottomRight, bottomLeft)
    }

    /// The whole picture.
    public static let full = Quad(topLeft: .zero, topRight: CGPoint(x: 1, y: 0), bottomRight: CGPoint(x: 1, y: 1), bottomLeft: CGPoint(x: 0, y: 1))

    /// Clockwise from the top left.
    public var corners: [CGPoint] {
        get { [topLeft, topRight, bottomRight, bottomLeft] }
        set { (topLeft, topRight, bottomRight, bottomLeft) = (newValue[0], newValue[1], newValue[2], newValue[3]) }
    }

    public var bounds: CGRect {
        let (x, y) = (corners.map(\.x), corners.map(\.y))
        return CGRect(x: x.min()!, y: y.min()!, width: x.max()! - x.min()!, height: y.max()! - y.min()!)
    }

    /// Whether the paper goes on beyond the picture at the top or at the bottom.
    public var isCut: Bool {
        let b = bounds
        return b.width < 0.97 && (max(topLeft.y, topRight.y) < 0.03 || min(bottomLeft.y, bottomRight.y) > 0.97)
    }

    /// Whether it goes on below.
    public var goesOn: Bool { isCut && max(bottomLeft.y, bottomRight.y) > 0.97 }

    public var area: CGFloat {
        let c = corners
        return abs((0..<4).reduce(0) { $0 + c[$1].x * c[($1 + 1) % 4].y - c[($1 + 1) % 4].x * c[$1].y }) / 2
    }

    public func map(_ f: (CGPoint) -> CGPoint) -> Quad {
        Quad(topLeft: f(topLeft), topRight: f(topRight), bottomRight: f(bottomRight), bottomLeft: f(bottomLeft))
    }

    public func scaled(to size: CGSize) -> Quad {
        map { CGPoint(x: $0.x * size.width, y: $0.y * size.height) }
    }

    /// How far the corner that differs most is away.
    public func distance(to other: Quad) -> CGFloat {
        zip(corners, other.corners).map { hypot($0.x - $1.x, $0.y - $1.y) }.max()!
    }

    public func moved(towards other: Quad, by share: CGFloat) -> Quad {
        var q = self
        q.corners = zip(corners, other.corners).map { CGPoint(x: $0.x + ($1.x - $0.x) * share, y: $0.y + ($1.y - $0.y) * share) }
        return q
    }

    /// Whether it can be a sheet of paper seen at an angle: convex, and no corner too sharp or too flat. `aspect`: width
    /// through height of the picture.
    public func isPlausible(aspect: CGFloat) -> Bool {
        let c = corners.map { CGPoint(x: $0.x * aspect, y: $0.y) }
        return (0..<4).allSatisfy { i in
            let (p, a, b) = (c[i], c[(i + 3) % 4], c[(i + 1) % 4])
            let (u, v) = (CGVector(dx: a.x - p.x, dy: a.y - p.y), CGVector(dx: b.x - p.x, dy: b.y - p.y))
            let (lu, lv) = (hypot(u.dx, u.dy), hypot(v.dx, v.dy))
            guard lu > 0.03, lv > 0.03, u.dx * v.dy - u.dy * v.dx < 0 else { return false }
            return abs((u.dx * v.dx + u.dy * v.dy) / (lu * lv)) < 0.64 // 50 to 130 degrees
        }
    }

    /// The same page with its text upright, if it lay on its side: the corner at the top left becomes the first.
    public func turned(_ quarters: Int) -> Quad {
        var q = self
        let c = corners
        q.corners = (0..<4).map { c[($0 + quarters % 4 + 4) % 4] }
        return q
    }
}
