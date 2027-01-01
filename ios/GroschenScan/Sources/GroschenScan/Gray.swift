import CoreImage

/// Shared by everything here: making one is expensive, using it from several threads is allowed.
let renderer = CIContext(options: [.cacheIntermediates: false])

/// A small grey picture to measure on.
struct Gray: Sendable {
    let width: Int
    let height: Int
    /// 0 to 1, row by row from the top.
    var px: [Float]

    init(width: Int, height: Int, px: [Float]) {
        (self.width, self.height, self.px) = (width, height, px)
    }

    /// `longest`: length of the longer side. Nil for an empty picture.
    init?(_ image: CIImage, longest: CGFloat) {
        self.init(image, scale: min(1, longest / max(image.extent.width, image.extent.height)))
    }

    init?(_ image: CIImage, scale: CGFloat) {
        let e = image.extent
        guard e.width >= 1, e.height >= 1, e.width.isFinite, e.height.isFinite else { return nil }
        let (w, h) = (max(1, Int((e.width * scale).rounded())), max(1, Int((e.height * scale).rounded())))
        let small = image
            .transformed(by: CGAffineTransform(translationX: -e.minX, y: -e.minY))
            .clampedToExtent()
            .applyingFilter("CILanczosScaleTransform", parameters: [kCIInputScaleKey: scale, kCIInputAspectRatioKey: 1])
        var bytes = [UInt8](repeating: 0, count: w * h)
        // the values as they are seen, not as light: thresholds are about what looks grey
        renderer.render(small, toBitmap: &bytes, rowBytes: w, bounds: CGRect(x: 0, y: 0, width: w, height: h), format: .L8, colorSpace: CGColorSpace(name: CGColorSpace.genericGrayGamma2_2))
        (width, height, px) = (w, h, bytes.map { Float($0) / 255 })
    }

    subscript(x: Int, y: Int) -> Float { px[y * width + x] }

    /// The value that this share of all pixels stays below.
    func level(_ share: Float) -> Float {
        var counts = [Int](repeating: 0, count: 256)
        for p in px { counts[Int(max(0, min(1, p)) * 255)] += 1 }
        var left = Int(Float(px.count) * share)
        for (v, n) in counts.enumerated() {
            left -= n
            if left <= 0 { return Float(v) / 255 }
        }
        return 1
    }
}
