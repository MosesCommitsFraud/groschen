import SwiftUI

/// Something is going on and somebody waits for it: a flat coin that turns on its edge. Nothing else in the app moves by
/// itself.
struct TurningCoin: View {
    @Environment(\.accessibilityReduceMotion) private var isCalm
    @Environment(\.scenePhase) private var scene
    @State private var start = Date.now
    var size: CGFloat = 22
    var ink = Color.ink
    /// Stands at this part of half a turn instead of turning by itself; for a pull with the finger.
    var held: CGFloat?

    var body: some View {
        TimelineView(.animation(paused: isCalm || held != nil || scene != .active)) { time in
            let turn = held.map(Double.init) ?? (isCalm ? 0 : Self.turns(after: time.date.timeIntervalSince(start)))
            Canvas { context, canvas in Self.draw(turn, in: &context, size: canvas, ink: ink) }
        }
        .frame(width: size, height: size)
        .accessibilityHidden(true)
    }

    /// Half turns; it rests for a moment whenever it shows its face.
    private static func turns(after seconds: Double) -> Double {
        let beats = max(0, seconds) / 0.85, part = min(1, beats.truncatingRemainder(dividingBy: 1) / 0.82)
        return beats.rounded(.down) + part * part * (3 - 2 * part)
    }

    private static func draw(_ turn: Double, in context: inout GraphicsContext, size: CGSize, ink: Color) {
        let angle = turn * .pi, high = min(size.width, size.height)
        let wide = high * abs(cos(angle)), edge = high * 0.17 * abs(sin(angle))
        // the near face wanders to one side, the edge shows on the other
        let x = (size.width - wide) / 2, y = (size.height - high) / 2, side: Double = cos(angle) * sin(angle) < 0 ? -1 : 1
        let near = CGRect(x: x - side * edge / 2, y: y, width: wide, height: high), far = near.offsetBy(dx: side * edge, dy: 0)
        var body = Path(ellipseIn: far)
        body.addRect(CGRect(x: min(near.midX, far.midX), y: y, width: edge, height: high))
        context.fill(body, with: .color(ink.opacity(0.4)))
        context.blendMode = .copy
        context.fill(Path(ellipseIn: near), with: .color(ink))
    }
}
