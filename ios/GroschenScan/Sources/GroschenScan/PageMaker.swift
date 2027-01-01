import CoreImage
import CoreImage.CIFilterBuiltins
import ImageIO
import UniformTypeIdentifiers

/// Makes a page out of a shot: straight, evenly lit, still a photo.
public enum PageMaker {
    /// The finished page. `isPart`: it will be joined with others, so nothing of the light may be left that would show
    /// where.
    public static func page(_ shot: CIImage, _ quad: Quad, isPart: Bool = false) -> CIImage {
        let even = clean(straighten(shot, quad), strength: isPart ? 1 : 0.85)
        return quad.isCut ? Level.level(even) : even
    }

    /// Seen from above. The quad is that of the page in the shot.
    public static func straighten(_ shot: CIImage, _ quad: Quad) -> CIImage {
        let e = shot.extent
        let q = quad.map { CGPoint(x: e.minX + $0.x * e.width, y: e.maxY - $0.y * e.height) }
        let f = CIFilter.perspectiveCorrection()
        f.inputImage = shot
        (f.topLeft, f.topRight, f.bottomRight, f.bottomLeft) = (q.topLeft, q.topRight, q.bottomRight, q.bottomLeft)
        f.crop = true
        var out = f.outputImage ?? shot
        if quad.isCut {
            // how high it must be is worked out from the perspective, which needs all four real corners
            let length = { (a: CGPoint, b: CGPoint) in hypot(a.x - b.x, a.y - b.y) }
            let (w, h) = (length(q.topLeft, q.topRight) + length(q.bottomLeft, q.bottomRight), length(q.topLeft, q.bottomLeft) + length(q.topRight, q.bottomRight))
            out = out.transformed(by: CGAffineTransform(scaleX: 1, y: h / w * out.extent.width / out.extent.height))
            out = out.cropped(to: out.extent.insetBy(dx: 0, dy: 0.5).integral)
        }
        return out.transformed(by: CGAffineTransform(translationX: -out.extent.minX, y: -out.extent.minY))
    }

    /// Takes out shadows and the tint of the light. The paper stays a little off white, and colours stay what they are.
    public static func clean(_ page: CIImage, strength: CGFloat = 0.85) -> CIImage {
        let e = page.extent
        // the colour of the paper in this light
        let paper = [CIVector(x: 1, y: 0, z: 0, w: 0), CIVector(x: 0, y: 1, z: 0, w: 0), CIVector(x: 0, y: 0, z: 1, w: 0)].compactMap { channel in
            Gray(page.applyingFilter("CIColorMatrix", parameters: ["inputRVector": channel, "inputGVector": channel, "inputBVector": channel]), longest: 240)?.level(0.8)
        }
        guard paper.count == 3, paper.min()! > 0.05 else { return page }
        // how bright the paper is everywhere: the brightest around each place, smoothed. What is much darker than the
        // paper is print or a picture on it, no shadow
        let scale = min(1, 160 / max(e.width, e.height))
        let floor = paper.map { pow(CGFloat($0), 2.2) * 0.22 } // filters count in light, not in what looks grey
        let light = page
            .clampedToExtent()
            .applyingFilter("CILanczosScaleTransform", parameters: [kCIInputScaleKey: scale, kCIInputAspectRatioKey: 1])
            .applyingFilter("CIMorphologyMaximum", parameters: [kCIInputRadiusKey: 5])
            .applyingGaussianBlur(sigma: 5)
            .applyingFilter("CIColorClamp", parameters: ["inputMinComponents": CIVector(x: floor[0], y: floor[1], z: floor[2], w: 1), "inputMaxComponents": CIVector(x: 1, y: 1, z: 1, w: 1)])
            .transformed(by: CGAffineTransform(scaleX: 1 / scale, y: 1 / scale))
        // page through light makes paper white; a part of the original keeps it a photo
        let even = light.applyingFilter("CIDivideBlendMode", parameters: [kCIInputBackgroundImageKey: page]).cropped(to: e)
        let mixed = page.applyingFilter("CIDissolveTransition", parameters: [kCIInputTargetImageKey: even, kCIInputTimeKey: strength]).cropped(to: e)
        let f = CIFilter.colorControls()
        f.inputImage = mixed
        (f.contrast, f.saturation, f.brightness) = (1.06, 1, 0)
        return (f.outputImage ?? mixed).cropped(to: e)
    }

    /// The raw shots of a receipt taken in parts, as one file.
    public static func pdf(_ shots: [URL]) -> Data? {
        let data = NSMutableData()
        guard let to = CGDataConsumer(data: data), let c = CGContext(consumer: to, mediaBox: nil, nil) else { return nil }
        for url in shots {
            // drawn from the file, the JPEG goes in as it is
            guard let s = CGImageSourceCreateWithURL(url as CFURL, nil), let image = CGImageSourceCreateImageAtIndex(s, 0, nil) else { return nil }
            var box = CGRect(x: 0, y: 0, width: CGFloat(image.width) / 4, height: CGFloat(image.height) / 4)
            c.beginPage(mediaBox: &box)
            c.draw(image, in: box)
            c.endPage()
        }
        c.closePDF()
        return data as Data
    }

    public static func render(_ image: CIImage) -> CGImage? {
        renderer.createCGImage(image, from: image.extent.integral, format: .RGBA8, colorSpace: CGColorSpace(name: CGColorSpace.sRGB))
    }

    /// `longest`: larger pictures are made smaller; more pixels than that do not make text easier to read.
    public static func jpeg(_ image: CIImage, longest: CGFloat = 3200, quality: CGFloat = 0.8) -> Data? {
        let size = max(image.extent.width, image.extent.height)
        let small = size <= longest ? image : image.applyingFilter("CILanczosScaleTransform", parameters: [kCIInputScaleKey: longest / size, kCIInputAspectRatioKey: 1])
        guard let cg = render(small) else { return nil }
        return jpeg(cg, quality: quality)
    }

    public static func jpeg(_ image: CGImage, quality: CGFloat = 0.8) -> Data? {
        let data = NSMutableData()
        guard let out = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(out, image, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
        return CGImageDestinationFinalize(out) ? data as Data : nil
    }
}
