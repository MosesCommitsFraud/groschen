import CoreGraphics
import Foundation

/// What the person should do. Only said when it is in the way of a good picture.
public enum ScanHint: Sendable, Equatable {
    case closer, light, glare, still
    /// The receipt does not fit: it can be taken in parts, from the top to the bottom.
    case long
    /// While it is taken in parts: go on downwards, or back to where the last part was.
    case onward, back
}

/// What is wanted next.
public enum ScanGoal: Sendable, Equatable {
    case page
    /// The next part of a long receipt. `moved`: how much of the last part has gone by, 0 to 1; nil if the place is not
    /// recognised.
    case part(moved: CGFloat?)
}

/// Follows the page from picture to picture and decides when to take the shot.
public struct Tracker: Sendable {
    public struct Verdict: Sendable, Equatable {
        /// Calm enough to be drawn.
        public var outline: Quad?
        public var hint: ScanHint?
        /// 0 to 1: how long it has been held still, as a share of what is needed.
        public var progress = 0.0
        public var shoot = false
    }

    /// How long the page has to lie still.
    static let hold = 0.55
    /// The same for a page that does not fit: perhaps the person is still moving away.
    static let holdCut = 1.5
    /// If it lies still that long and nothing but the sharpness is in doubt, the shot will show.
    static let holdSoft = 2.5
    /// How long something has to be wrong before it is said, and how long it stays.
    static let patience = 0.9

    private var outline: Quad?
    private var anchor: Quad?
    private var stillSince: TimeInterval?
    private var lostSince: TimeInterval?
    private var wrong: (hint: ScanHint, since: TimeInterval)?
    /// The page that was just taken: not again before something changes.
    private var taken: Quad?
    private var movedAt: CGFloat?

    public init() {}

    /// After a shot, whoever triggered it.
    public mutating func didShoot() {
        taken = outline ?? .full
        (anchor, stillSince, movedAt) = (nil, nil, nil)
    }

    /// The same page is wanted again, after one was thrown away.
    public mutating func forget() { self = Tracker() }

    /// `aspect`: width through height of the picture. `quality`: of the page in it. `isNew`: something else is printed on it
    /// than on the page that was taken last; the next sheet often lies exactly where the one before was.
    public mutating func see(_ found: Quad?, quality: Quality?, aspect: CGFloat, goal: ScanGoal = .page, isNew: Bool = false, at time: TimeInterval) -> Verdict {
        guard let found else {
            if lostSince == nil { lostSince = time }
            // single pictures without the page are normal
            guard time - lostSince! > 0.35 else { return Verdict(outline: outline) }
            (outline, anchor, stillSince, taken) = (nil, nil, nil, nil)
            return Verdict(hint: say(quality?.isDark == true ? .light : nil, at: time))
        }
        lostSince = nil
        if let old = outline, old.distance(to: found) < 0.14 {
            // small differences are jitter, large ones a movement to keep up with
            outline = old.moved(towards: found, by: min(0.85, 0.22 + old.distance(to: found) * 9))
        } else {
            outline = found
        }
        if let taken, isNew || taken.distance(to: found) > 0.2 { self.taken = nil }
        var v = Verdict(outline: outline)
        let b = found.bounds
        let goesOn = b.maxY > 0.985 && b.width < 0.9

        // along a long receipt its outline stays where it is, so what is printed has to stand still too
        var isSame = anchor.map { $0.distance(to: found) < 0.014 } ?? false
        if case .part(let moved) = goal {
            if abs((moved ?? 0) - (movedAt ?? .infinity)) > 0.03 { isSame = false }
            if !isSame { movedAt = moved ?? 0 }
        }
        if isSame {
            if stillSince == nil { stillSince = time }
        } else {
            (anchor, stillSince) = (found, nil)
        }
        let still = stillSince.map { time - $0 }

        // a till receipt is narrow: what counts is the longer side
        let problem: ScanHint? = if quality?.isDark == true { .light }
            else if max(b.height, b.width) < 0.45 || b.width < 0.16 { .closer }
            else if quality?.hasGlare == true { .glare }
            else if still == nil || quality?.isSharp == false && still! < Self.holdSoft { .still }
            else { nil }

        switch goal {
        case .page:
            guard taken == nil else { return v }
            v.hint = say(problem ?? (goesOn ? .long : nil), at: time)
            guard problem == nil, let still else { return v }
            v.progress = min(1, still / (goesOn ? Self.holdCut : Self.hold))
        case .part(let moved):
            // the end is there: what is left is taken however little it is
            let enough = moved.map { $0 > (goesOn ? 0.4 : 0.04) } ?? false
            v.hint = enough ? say(problem, at: time) : say(moved == nil ? .back : .onward, at: time) ?? .onward
            guard enough, problem == nil, let still else { return v }
            v.progress = min(1, still / Self.hold)
        }
        v.shoot = v.progress >= 1
        return v
    }

    private mutating func say(_ hint: ScanHint?, at time: TimeInterval) -> ScanHint? {
        guard let hint else {
            wrong = nil
            return nil
        }
        if wrong?.hint != hint { wrong = (hint, time) }
        return time - wrong!.since > Self.patience ? hint : nil
    }
}
