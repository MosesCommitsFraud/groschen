#if DEBUG && targetEnvironment(simulator)
import AVFoundation
import CoreImage
import GroschenScan
import GroschenStage

/// The simulator has no camera: sample receipts on a table, held by a hand that is not quite still. They are read from
/// the repository, so no build contains them.
/// Launch arguments: `-samples taxi,hotel` for which ones, `-long YES` for one that does not fit, `-dim YES` and
/// `-lamp YES` for bad light.
final class StagedCamera: FrameSource {
    let frames: AsyncStream<Frame>
    let session: AVCaptureSession? = nil
    let hasLight = true
    private let pass: AsyncStream<Frame>.Continuation
    private var running: Task<Void, Never>?
    private var shots = 0
    private var started = Date.now
    private var light = false

    private static let folder = URL(filePath: #filePath).appending(path: "../../../../crates/samples/files").standardized
    private let names = (UserDefaults.standard.string(forKey: "samples") ?? "tankstelle,hotel,restaurant,taxi").split(separator: ",").map(String.init)
    private let isLong = UserDefaults.standard.bool(forKey: "long")

    init() {
        (frames, pass) = AsyncStream.makeStream(bufferingPolicy: .bufferingNewest(1))
    }

    func start() async throws {
        started = .now
        running = Task { [weak self] in
            while let self, !Task.isCancelled {
                let scene = self.scene()
                if let image = await Self.render(scene, size: CGSize(width: 756, height: 1008)) {
                    // the simulator cannot find a page that goes on beyond the picture
                    self.pass.yield(Frame(image: CIImage(cgImage: image), quad: scene.isLong ? Self.longQuad(scene) : nil))
                }
                guard (try? await Task.sleep(for: .milliseconds(90))) != nil else { return }
            }
        }
    }

    func stop() { running?.cancel() }
    func setLight(_ on: Bool) { light = on }
    func focus(at point: CGPoint) {}

    func shoot() async throws -> Data {
        guard let image = await Self.render(scene(), size: CGSize(width: 3024, height: 4032)), let data = PageMaker.jpeg(image, quality: 0.85) else { throw CameraError.failed }
        shots += 1
        started = .now
        return data
    }

    private struct Scene: Sendable {
        var papers: [URL]
        var isLong: Bool
        /// How far the phone has moved down a long receipt, 0 to 1.
        var way: CGFloat = 0
        /// Since the receipt came into the picture.
        var time: Double
        var light: Double
        var lamp: Bool
    }

    private func scene() -> Scene {
        let time = Date.now.timeIntervalSince(started)
        let d = UserDefaults.standard
        let papers = isLong ? ["buero", "baeckerei", "schweiz", "tankstelle"] : [names[shots % names.count]]
        // after each part the hand goes on by half a picture
        let way = isLong ? min(1, (CGFloat(max(0, shots - 1)) + min(1, CGFloat(time) / 1.5) * (shots > 0 ? 1 : 0)) * 0.5) : 0
        return Scene(
            papers: papers.map { Self.folder.appending(path: "\($0).jpg") }, isLong: isLong, way: way, time: isLong ? 9 : time,
            light: d.bool(forKey: "dim") && !light ? 0.2 : 0.85, lamp: d.bool(forKey: "lamp") && shots == 0)
    }

    @concurrent nonisolated private static func render(_ scene: Scene, size: CGSize) async -> CGImage? {
        let papers = scene.papers.compactMap { Stage.paper($0) }
        guard let first = papers.first else { return nil }
        var stage = Stage()
        stage.size = size
        stage.light = scene.light
        stage.noise = 0.02
        stage.shadow = 0.3
        // swings in, then only trembles
        let swing = CGFloat(0.12 * exp(-scene.time * 2.2)), t = scene.time
        let hand = CGPoint(x: swing + 0.0016 * sin(t * 5), y: swing * 0.7 + 0.0016 * cos(t * 4))
        if scene.lamp { stage.glare = CGPoint(x: 0.56, y: 0.52) }
        guard scene.isLong else {
            // the next receipt needs a moment to be laid down
            if scene.time < 0.5 { stage.quad = Quad.full.map { CGPoint(x: $0.x + 3, y: $0.y) } } else {
                stage.lay(first, fills: 0.78)
                stage.quad = stage.quad.map { CGPoint(x: $0.x + hand.x, y: $0.y + hand.y) }
            }
            return stage.shoot(first)
        }
        let (w, h) = (first.width, papers.reduce(0) { $0 + $1.height })
        guard let c = CGContext(data: nil, width: w, height: h, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        var y = h
        for p in papers {
            y -= p.height
            c.draw(p, in: CGRect(x: 0, y: y, width: w, height: p.height))
        }
        let window = Int(Double(w) * 2.4)
        guard let part = c.makeImage()?.cropping(to: CGRect(x: 0, y: Int(CGFloat(h - window) * scene.way), width: w, height: window)) else { return nil }
        stage.quad = longQuad(scene, beyond: 0.01)
        return stage.shoot(part)
    }

    nonisolated private static func longQuad(_ scene: Scene, beyond: CGFloat = 0) -> Quad {
        // the end of the receipt comes into the picture
        let end = scene.way >= 1 ? 0.95 : 1 + beyond
        let x = 0.0016 * sin(Date.now.timeIntervalSinceReferenceDate * 3)
        return Quad(topLeft: CGPoint(x: 0.21 + x, y: -beyond), topRight: CGPoint(x: 0.77 + x, y: -beyond), bottomRight: CGPoint(x: 0.79 + x, y: end), bottomLeft: CGPoint(x: 0.19 + x, y: end))
    }
}
#endif
