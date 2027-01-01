import Observation
import SwiftUI

/// Coins with a weight: they fall, push each other aside and come to rest. Where nothing moves, nothing is worked out.
@Observable
final class Heap {
    struct Thing: Equatable {
        let id: String
        let glyph: Glyph
        let state: CoinState
        /// In cents; a larger amount is a larger coin.
        let cents: Int64

        var radius: CGFloat { min(50, max(17, 8 + 2.7 * sqrt(CGFloat(max(0, cents)) / 100))) }
    }

    struct Ball {
        var thing: Thing
        var r: CGFloat
        var x: CGFloat, y: CGFloat
        var vx: CGFloat = 0, vy: CGFloat = 0
        /// How far it has turned, and how fast it does.
        var angle: CGFloat, spin: CGFloat = 0
        /// On its way out, past everything else.
        var leaves = false
    }

    private static let gravity: CGFloat = 2600
    private static let bounce: CGFloat = 0.34

    private(set) var isAwake = false
    @ObservationIgnored private(set) var balls: [Ball] = []
    @ObservationIgnored private var room = CGSize.zero
    @ObservationIgnored private var last: Date?
    @ObservationIgnored private var still = 0

    /// `things`: the latest first. Those there is no room for are left out.
    func show(_ things: [Thing], in room: CGSize, free: CGFloat, isCalm: Bool) {
        guard room.width > 0, room.height > 0 else { return }
        let isNew = self.room == .zero
        if self.room != room { self.room = room; isAwake = true }
        var left = room.width * room.height * free * 0.5
        let wanted = things.prefix { left -= .pi * $0.radius * $0.radius; return left > 0 }
        let ids = Set(wanted.map(\.id)), known = Set(balls.filter { !$0.leaves }.map(\.thing.id))
        for i in balls.indices where !balls[i].leaves {
            guard let now = wanted.first(where: { $0.id == balls[i].thing.id }) else { continue }
            if now != balls[i].thing { balls[i].thing = now; balls[i].r = now.radius; isAwake = true }
        }
        for i in balls.indices where !balls[i].leaves && !ids.contains(balls[i].thing.id) {
            // out over the right edge
            (balls[i].leaves, balls[i].vx, balls[i].vy) = (true, 520, -760)
            isAwake = true
        }
        // the large ones first, so that the small ones lie on top; each a little higher, so that they come one after the other
        var above: CGFloat = 10
        for thing in wanted.filter({ !known.contains($0.id) }).sorted(by: { isNew && $0.cents > $1.cents }) {
            let r = thing.radius
            balls.append(Ball(thing: thing, r: r, x: .random(in: r...max(r + 1, room.width - r)), y: -r - above, vx: .random(in: -130...130), vy: 60, angle: .random(in: -1...1)))
            above += r * 2.4
            isAwake = true
        }
        still = 0
        if isCalm, isAwake {
            for _ in 0..<700 { step(1 / 120) }
            settle()
        }
    }

    func thing(at point: CGPoint) -> Thing? {
        balls.last { !$0.leaves && hypot($0.x - point.x, $0.y - point.y) <= $0.r }?.thing
    }

    /// Called for every picture while something moves.
    func advance(to now: Date) {
        guard isAwake else { return }
        var time = min(0.034, max(0, now.timeIntervalSince(last ?? now)))
        last = now
        while time > 0 {
            step(1 / 240)
            time -= 1 / 240
        }
        let fastest = balls.map { hypot($0.vx, $0.vy) + abs($0.spin) * 6 }.max() ?? 0
        still = fastest < 16 ? still + 1 : 0
        // not while the picture is being made
        if still > 40 || balls.isEmpty { Task { self.settle() } }
    }

    private func settle() {
        (isAwake, last) = (false, nil)
    }

    private func step(_ dt: CGFloat) {
        let w = room.width, h = room.height
        for i in balls.indices {
            balls[i].vy += Self.gravity * dt
            balls[i].x += balls[i].vx * dt
            balls[i].y += balls[i].vy * dt
            balls[i].angle += balls[i].spin * dt
            // at rest the picture on it stands upright
            if hypot(balls[i].vx, balls[i].vy) < 90 { balls[i].spin += (-sin(balls[i].angle) * 26 - balls[i].spin * 5) * dt }
        }
        for _ in 0..<3 {
            for i in balls.indices {
                for j in balls.indices where j > i { push(i, j) }
            }
            for i in balls.indices where !balls[i].leaves {
                let r = balls[i].r
                if balls[i].x < r { (balls[i].x, balls[i].vx) = (r, abs(balls[i].vx) * Self.bounce) }
                if balls[i].x > w - r { (balls[i].x, balls[i].vx) = (w - r, -abs(balls[i].vx) * Self.bounce) }
                if balls[i].y > h - r {
                    balls[i].y = h - r
                    balls[i].vy = balls[i].vy > 120 ? -balls[i].vy * Self.bounce : 0
                    balls[i].vx *= 0.994
                    if abs(balls[i].vx) > 40 { balls[i].spin = balls[i].vx / r }
                }
            }
        }
        balls.removeAll { $0.leaves && ($0.x - $0.r > w + 20 || $0.y - $0.r > h + 20) }
    }

    /// Two that touch get out of each other, and the heavier one less.
    private func push(_ i: Int, _ j: Int) {
        let p = balls[i], q = balls[j]
        guard !p.leaves, !q.leaves else { return }
        let (x, y) = (q.x - p.x, q.y - p.y), distance = max(0.01, hypot(x, y)), overlap = p.r + q.r + 1 - distance
        guard overlap > 0 else { return }
        let (nx, ny) = (x / distance, y / distance), light = (p: 1 / (p.r * p.r), q: 1 / (q.r * q.r)), both = light.p + light.q
        balls[i].x -= nx * overlap * light.p / both * 0.8
        balls[i].y -= ny * overlap * light.p / both * 0.8
        balls[j].x += nx * overlap * light.q / both * 0.8
        balls[j].y += ny * overlap * light.q / both * 0.8
        let towards = (q.vx - p.vx) * nx + (q.vy - p.vy) * ny
        if towards < 0 {
            let force = -(1 + (towards < -120 ? Self.bounce : 0)) * towards / both
            balls[i].vx -= force * light.p * nx
            balls[i].vy -= force * light.p * ny
            balls[j].vx += force * light.q * nx
            balls[j].vy += force * light.q * ny
        }
        let along = ((q.vx - p.vx) * -ny + (q.vy - p.vy) * nx) * 0.03 / both
        balls[i].vx += along * light.p * -ny
        balls[i].vy += along * light.p * nx
        balls[j].vx -= along * light.q * -ny
        balls[j].vy -= along * light.q * nx
    }
}

/// The heap on the green. A tap on a coin opens its receipt; for VoiceOver the list below says the same.
struct HeapView: View {
    @Environment(\.accessibilityReduceMotion) private var isCalm
    let heap: Heap
    let things: [Heap.Thing]
    /// How much of the height the coins may fill: above it stands the sum.
    let free: CGFloat
    let open: (String) -> Void

    var body: some View {
        GeometryReader { page in
            TimelineView(.animation(paused: !heap.isAwake)) { time in
                Canvas { canvas, _ in
                    heap.advance(to: time.date)
                    for ball in heap.balls {
                        guard let coin = canvas.resolveSymbol(id: ball.thing.id) else { continue }
                        var place = canvas
                        place.translateBy(x: ball.x, y: ball.y)
                        place.rotate(by: .radians(ball.angle))
                        place.draw(coin, in: CGRect(x: -ball.r, y: -ball.r, width: ball.r * 2, height: ball.r * 2))
                    }
                } symbols: {
                    // those on their way out are in no list any more
                    ForEach(things + heap.balls.filter(\.leaves).map(\.thing), id: \.id) { thing in
                        Coin(glyph: thing.glyph, state: thing.state, size: thing.radius * 2, ground: .till, isAlone: true)
                            .environment(\.dynamicTypeSize, .large)
                            .tag(thing.id)
                    }
                }
            }
            .contentShape(.rect)
            .onTapGesture { if let thing = heap.thing(at: $0) { open(thing.id) } }
            .onChange(of: things, initial: true) { _, now in heap.show(now, in: page.size, free: free, isCalm: isCalm) }
            .onChange(of: page.size) { _, now in heap.show(things, in: now, free: free, isCalm: isCalm) }
        }
        .accessibilityHidden(true)
    }
}
