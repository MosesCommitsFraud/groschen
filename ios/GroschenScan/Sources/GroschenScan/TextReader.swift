import CoreImage
import Foundation
import Vision

/// What the iPhone itself can read on a page.
public struct ReadPage: Sendable, Equatable {
    /// Line by line as printed; what stands apart in a line is separated by two spaces.
    public var text: String
    /// Contents of QR codes.
    public var codes: [String]
    /// The iPhone could not look at it, which says nothing about what is there.
    public var hasFailed = false

    public init(text: String = "", codes: [String] = []) {
        (self.text, self.codes) = (text, codes)
    }
}

public enum TextReader {
    struct Piece: Sendable {
        let text: String
        /// In pixels, from the top left.
        let box: CGRect
    }

    /// A page takes one or two seconds, on an old iPhone a few.
    private static let patience = Patience(limit: 12)

    /// Always returns, even if the recognition does not.
    public static func read(_ page: CGImage) async -> ReadPage { await read(page, patience: patience) }

    static func read(_ page: CGImage, patience: Patience) async -> ReadPage {
        let size = CGSize(width: page.width, height: page.height)
        let codes = await patience.wait { await codes(page) }

        // print on a very long page would become too small to be read: piece by piece, each line in the piece whose
        // middle part it lies in
        let (step, lap) = (size.width * 2, size.width * 0.3)
        var pieces: [Piece] = [], hasFailed = codes == nil
        var top: CGFloat = 0
        while true {
            let isLast = top + step + lap >= size.height
            let part = CGRect(x: 0, y: top, width: size.width, height: isLast ? size.height - top : step)
            guard let image = top == 0 && isLast ? page : page.cropping(to: part) else { break }
            let (from, to) = (top == 0 ? 0 : top + lap / 2, isLast ? size.height : top + step - lap / 2)
            let found = await patience.wait { await lines(image) } ?? nil
            if found == nil { hasFailed = true }
            pieces += (found ?? []).compactMap { p in
                let box = p.box.offsetBy(dx: 0, dy: top)
                return box.midY >= from && box.midY < to ? Piece(text: p.text, box: box) : nil
            }
            if isLast { break }
            top += step - lap
        }
        var page = ReadPage(text: layOut(pieces), codes: codes ?? [])
        page.hasFailed = hasFailed
        return page
    }

    private static func codes(_ page: CGImage) async -> [String] {
        var request = DetectBarcodesRequest()
        request.symbologies = [.qr]
        var found = ((try? await ImageRequestHandler(page).perform(request)) ?? []).compactMap(\.payloadString)
        if found.isEmpty {
            // the older detector sometimes still gets the very dense codes of cash registers
            let old = CIDetector(ofType: CIDetectorTypeQRCode, context: nil, options: [CIDetectorAccuracy: CIDetectorAccuracyHigh])
            found = (old?.features(in: CIImage(cgImage: page)) ?? []).compactMap { ($0 as? CIQRCodeFeature)?.messageString }
        }
        return Array(Set(found)).sorted()
    }

    /// nil: it did not work.
    private static func lines(_ image: CGImage) async -> [Piece]? {
        var request = RecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = [Locale.Language(identifier: "de-DE"), Locale.Language(identifier: "en-US")]
        // numbers and names of shops are no words; correcting them only does harm
        request.usesLanguageCorrection = false
        let size = CGSize(width: image.width, height: image.height)
        var found = try? await ImageRequestHandler(image).perform(request)
        if found == nil {
            // in the background the graphics processor is not to be had
            for (stage, devices) in request.supportedComputeStageDevices {
                if let cpu = devices.first(where: { if case .cpu = $0 { true } else { false } }) { request.setComputeDevice(cpu, for: stage) }
            }
            found = try? await ImageRequestHandler(image).perform(request)
        }
        return found?.compactMap { o in
            o.topCandidates(1).first.map { Piece(text: $0.string, box: o.boundingBox.toImageCoordinates(size, origin: .upperLeft)) }
        }
    }

    /// Puts together what stands in one line: on a receipt the amount is far away from what it is for.
    static func layOut(_ pieces: [Piece]) -> String {
        var rows: [[Piece]] = []
        for p in pieces.sorted(by: { $0.box.midY < $1.box.midY }) {
            // a line may rise or fall a little: what matters is the neighbour, not the first word
            if let last = rows.last, let near = last.min(by: { abs($0.box.midX - p.box.midX) < abs($1.box.midX - p.box.midX) }),
               abs(near.box.midY - p.box.midY) < min(near.box.height, p.box.height) * 0.55,
               !last.contains(where: { min($0.box.maxX, p.box.maxX) - max($0.box.minX, p.box.minX) > min($0.box.width, p.box.width) * 0.3 }) {
                rows[rows.count - 1].append(p)
            } else {
                rows.append([p])
            }
        }
        return rows.map { $0.sorted { $0.box.minX < $1.box.minX }.map(\.text).joined(separator: "  ") }.joined(separator: "\n")
    }
}
