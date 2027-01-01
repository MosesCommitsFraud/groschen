import CoreGraphics
import CoreImage
import Foundation
import GroschenScan
import ImageIO

/// Takes photos of receipts that were never on a table: perspective, shadow, a restless background, noise and blur.
public struct Stage: Sendable {
    public var size = CGSize(width: 1512, height: 2016)
    /// Where the paper lies in the picture.
    public var quad = Quad(topLeft: CGPoint(x: 0.2, y: 0.12), topRight: CGPoint(x: 0.78, y: 0.09), bottomRight: CGPoint(x: 0.84, y: 0.9), bottomLeft: CGPoint(x: 0.16, y: 0.92))
    /// 0 none, 1 dark.
    public var shadow = 0.45
    public var noise = 0.03
    /// Radius in pixels.
    public var blur = 0.0
    /// 1 as it is, less is darker.
    public var light = 0.86
    /// Centre of a lamp's reflection on the picture, 0 to 1 from the top left.
    public var glare: CGPoint?

    public init() {}

    private static let context = CIContext(options: [.workingColorSpace: NSNull()])

    /// The paper alone: the samples lie on a grey table and are turned a little.
    public static func paper(_ url: URL) -> CGImage? {
        guard let s = CGImageSourceCreateWithURL(url as CFURL, nil), let i = CGImageSourceCreateImageAtIndex(s, 0, nil) else { return nil }
        return i.cropping(to: CGRect(x: 0, y: 0, width: i.width, height: i.height).insetBy(dx: 53, dy: 53))
    }

    public func shoot(_ paper: CGImage) -> CGImage? {
        let frame = CGRect(origin: .zero, size: size)
        let q = quad.map { CGPoint(x: $0.x * size.width, y: (1 - $0.y) * size.height) }
        let vector = { (p: CGPoint) in CIVector(x: p.x, y: p.y) }

        // a wooden table: streaks that are easily taken for edges
        let random = CIFilter(name: "CIRandomGenerator")!.outputImage!
        let streaks = random
            .transformed(by: CGAffineTransform(scaleX: 60, y: 2.5))
            .applyingFilter("CIColorMatrix", parameters: ["inputRVector": CIVector(x: 0.16, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: 0.13, y: 0, z: 0, w: 0), "inputBVector": CIVector(x: 0.09, y: 0, z: 0, w: 0), "inputAVector": CIVector(x: 0, y: 0, z: 0, w: 0), "inputBiasVector": CIVector(x: 0.36, y: 0.27, z: 0.19, w: 1)])
            .applyingGaussianBlur(sigma: 1.5)
            .cropped(to: frame)

        let sheet = CIImage(cgImage: paper).applyingFilter("CIPerspectiveTransform", parameters: [
            "inputTopLeft": vector(q.topLeft), "inputTopRight": vector(q.topRight), "inputBottomRight": vector(q.bottomRight), "inputBottomLeft": vector(q.bottomLeft),
        ])
        // paper throws a soft shadow on the table
        let under = sheet
            .applyingFilter("CIColorMatrix", parameters: ["inputRVector": CIVector(x: 0, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: 0, y: 0, z: 0, w: 0), "inputBVector": CIVector(x: 0, y: 0, z: 0, w: 0), "inputAVector": CIVector(x: 0, y: 0, z: 0, w: 0.5)])
            .transformed(by: CGAffineTransform(translationX: 9, y: -12))
            .applyingGaussianBlur(sigma: 10)
        var scene = sheet.composited(over: under).composited(over: streaks).cropped(to: frame)

        // the phone stands between lamp and paper
        if shadow > 0 {
            let dark = CIFilter(name: "CISmoothLinearGradient", parameters: [
                "inputPoint0": CIVector(x: size.width * 0.35, y: size.height * 0.3), "inputPoint1": CIVector(x: size.width * 0.6, y: size.height * 0.55),
                "inputColor0": CIColor(red: 1 - shadow, green: 1 - shadow, blue: 1 - shadow * 0.9), "inputColor1": CIColor.white,
            ])!.outputImage!.cropped(to: frame)
            scene = scene.applyingFilter("CIMultiplyCompositing", parameters: [kCIInputBackgroundImageKey: dark])
        }
        // lamps are warm
        scene = scene.applyingFilter("CIColorMatrix", parameters: ["inputRVector": CIVector(x: light, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: 0, y: light * 0.97, z: 0, w: 0), "inputBVector": CIVector(x: 0, y: 0, z: light * 0.88, w: 0)])
        if let glare {
            let at = CIVector(x: glare.x * size.width, y: (1 - glare.y) * size.height)
            let lamp = CIFilter(name: "CIRadialGradient", parameters: [
                "inputCenter": at, "inputRadius0": size.width * 0.07, "inputRadius1": size.width * 0.16, "inputColor0": CIColor.white, "inputColor1": CIColor(red: 1, green: 1, blue: 1, alpha: 0),
            ])!.outputImage!.cropped(to: frame)
            scene = lamp.composited(over: scene)
        }
        if blur > 0 { scene = scene.clampedToExtent().applyingGaussianBlur(sigma: blur).cropped(to: frame) }
        if noise > 0 {
            let grain = random
                .applyingFilter("CIColorMatrix", parameters: ["inputRVector": CIVector(x: noise, y: 0, z: 0, w: 0), "inputGVector": CIVector(x: noise, y: 0, z: 0, w: 0), "inputBVector": CIVector(x: noise, y: 0, z: 0, w: 0), "inputAVector": CIVector(x: 0, y: 0, z: 0, w: 0), "inputBiasVector": CIVector(x: -noise / 2, y: -noise / 2, z: -noise / 2, w: 0)])
                .transformed(by: CGAffineTransform(translationX: 311, y: 97))
                .cropped(to: frame)
            scene = scene.applyingFilter("CIAdditionCompositing", parameters: [kCIInputBackgroundImageKey: grain])
        }
        return Self.context.createCGImage(scene.cropped(to: frame), from: frame, format: .RGBA8, colorSpace: CGColorSpace(name: CGColorSpace.sRGB)!)
    }

    /// Paper as wide as its height allows, in the middle of the picture, seen slightly from the side.
    public mutating func lay(_ paper: CGImage, fills: CGFloat = 0.8, tilt: CGFloat = 0.03) {
        let (w, h) = (CGFloat(paper.width), CGFloat(paper.height))
        let scale = min(size.width * fills / w, size.height * fills / h)
        let (x, y) = (w * scale / size.width / 2, h * scale / size.height / 2)
        quad = Quad(
            topLeft: CGPoint(x: 0.5 - x + tilt, y: 0.5 - y), topRight: CGPoint(x: 0.5 + x - tilt * 0.4, y: 0.5 - y - tilt * 0.5),
            bottomRight: CGPoint(x: 0.5 + x + tilt * 0.3, y: 0.5 + y), bottomLeft: CGPoint(x: 0.5 - x - tilt * 0.2, y: 0.5 + y + tilt * 0.4))
    }
}
