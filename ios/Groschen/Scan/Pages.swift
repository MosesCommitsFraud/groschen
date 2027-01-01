import CoreGraphics
import CoreImage
import Foundation
import GroschenScan
import ImageIO

/// One shot and where the paper lies on it.
nonisolated struct Shot: Sendable, Hashable {
    let id = UUID()
    let url: URL
    var quad: Quad

    static func == (a: Shot, b: Shot) -> Bool { a.id == b.id && a.quad == b.quad }
    func hash(into hasher: inout Hasher) { hasher.combine(id) }
}

/// A page as it will be handed in. A long receipt is one page made of several shots.
nonisolated struct ScanPage: Identifiable, Sendable {
    let id = UUID()
    var shots: [Shot]
    /// The finished picture.
    var url: URL
    /// For the screen.
    var image: CGImage
    var quality: Quality

    /// Whether another shot would be better.
    var problem: String? {
        if quality.hasGlare { return "Auf der Seite spiegelt sich etwas." }
        if !quality.isSharp { return "Die Seite ist unscharf." }
        return nil
    }
}

nonisolated enum PageWork {
    /// A shot of the camera as it is kept: upright, as a JPEG. The quad is looked for on it again, where it can be seen best.
    @concurrent static func keep(_ data: Data, near expected: Quad?, in folder: URL) async -> Shot? {
        guard let image = upright(data) else { return nil }
        let quad = await PageFinder().find(in: image, near: expected)
        return keep(image, quad: quad ?? .full, in: folder)
    }

    private static func keep(_ image: CIImage, quad: Quad, in folder: URL) -> Shot? {
        let url = folder.appending(path: "\(UUID().uuidString).jpg")
        guard let jpeg = PageMaker.jpeg(image, longest: 4032, quality: 0.82), (try? jpeg.write(to: url)) != nil else { return nil }
        return Shot(url: url, quad: quad)
    }

    /// A picture from the library. What is no photo of a receipt, such as a screenshot, stays as it is.
    @concurrent static func take(_ data: Data, in folder: URL) async -> ScanPage? {
        guard let image = upright(data) else { return nil }
        let quad = isPhoto(data) ? await PageFinder().find(in: image, exact: true) : nil
        guard let shot = keep(image, quad: quad.flatMap { $0.area > 0.12 ? $0 : nil } ?? .full, in: folder) else { return nil }
        return await page([shot], in: folder)
    }

    /// Makes the finished page. Nil if the parts do not clearly belong together.
    @concurrent static func page(_ shots: [Shot], in folder: URL) async -> ScanPage? {
        var parts: [CIImage] = []
        var quality = Quality.unknown
        for shot in shots {
            guard let image = CIImage(contentsOf: shot.url) else { return nil }
            let isWhole = shot.quad == .full
            if !isWhole, let q = Quality(page: PageMaker.straighten(image, shot.quad)) {
                quality = Quality(sharpness: min(quality.sharpness, q.sharpness), light: min(quality.light, q.light), glare: max(quality.glare, q.glare))
            }
            // drawn once, so that what follows does not start from the shot every time
            guard let page = PageMaker.render(isWhole ? image : PageMaker.page(image, shot.quad, isPart: shots.count > 1)) else { return nil }
            parts.append(CIImage(cgImage: page))
        }
        guard let whole = parts.count > 1 ? Stitcher.join(parts) : parts.first else { return nil }
        let (w, h) = (whole.extent.width, whole.extent.height)
        // a long one keeps the width that it takes to read it
        let longest = max(3000, min(1300, w) / w * h)
        let url = folder.appending(path: "\(UUID().uuidString).jpg")
        guard let jpeg = PageMaker.jpeg(whole, longest: longest, quality: 0.78), (try? jpeg.write(to: url)) != nil,
              let small = thumbnail(url, pixels: Int(max(1800, 700 / w * h))) else { return nil }
        return ScanPage(shots: shots, url: url, image: small, quality: quality)
    }

    static func thumbnail(_ url: URL, pixels: Int) -> CGImage? {
        guard let s = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateThumbnailAtIndex(s, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: pixels,
        ] as CFDictionary)
    }

    static func upright(_ data: Data) -> CIImage? {
        guard let i = CIImage(data: data, options: [.applyOrientationProperty: true]) else { return nil }
        return i.transformed(by: CGAffineTransform(translationX: -i.extent.minX, y: -i.extent.minY))
    }

    /// Cameras note what they were set to; screenshots and saved pictures have nothing of the kind.
    static func isPhoto(_ data: Data) -> Bool {
        guard let s = CGImageSourceCreateWithData(data as CFData, nil), let all = CGImageSourceCopyPropertiesAtIndex(s, 0, nil) as? [CFString: Any] else { return false }
        let exif = all[kCGImagePropertyExifDictionary] as? [CFString: Any]
        return exif?[kCGImagePropertyExifExposureTime] != nil || exif?[kCGImagePropertyExifFNumber] != nil
    }
}
