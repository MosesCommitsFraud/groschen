import CoreImage.CIFilterBuiltins
import UIKit

enum QRCode {
    /// One pixel per module; the view enlarges it without smoothing.
    static func picture(_ text: String) -> UIImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let out = filter.outputImage, let image = CIContext().createCGImage(out, from: out.extent) else { return nil }
        return UIImage(cgImage: image)
    }
}
