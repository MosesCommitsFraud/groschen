import ImageIO
import SwiftUI

/// Pictures of receipts, no larger in memory than they are shown.
enum Pictures {
    private static let cache: NSCache<NSString, CGImage> = {
        let c = NSCache<NSString, CGImage>()
        c.totalCostLimit = 60 * 1024 * 1024
        return c
    }()

    /// Fetches the file from the server if it is not here.
    static func load(_ id: String, pixels: Int, from store: Store) async throws -> CGImage? {
        let key = "\(id) \(pixels)" as NSString
        if let image = cache.object(forKey: key) { return image }
        let path = if let here = store.core.fileHere(id: id) { here } else { try await store.core.file(id: id) }
        guard let image = await read(URL(filePath: path), pixels: pixels) else { return nil }
        cache.setObject(image, forKey: key, cost: image.bytesPerRow * image.height)
        return image
    }

    @concurrent nonisolated static func read(_ url: URL, pixels: Int) async -> CGImage? {
        guard let source = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        return CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceShouldCacheImmediately: true, kCGImageSourceThumbnailMaxPixelSize: pixels,
        ] as CFDictionary)
    }
}

/// One page of a receipt.
struct PageImage: View {
    @Environment(Store.self) private var store
    let id: String
    /// Length of the longer side.
    var pixels = 1600
    @State private var image: CGImage?
    @State private var problem: String?

    var body: some View {
        ZStack {
            if let image {
                Image(decorative: image, scale: 1).resizable().scaledToFit()
            } else if let problem {
                Text(problem).font(.text(.footnote)).foregroundStyle(.secondary).multilineTextAlignment(.center).padding()
            } else {
                ProgressView()
            }
        }
        .task(id: id) {
            do {
                image = try await Pictures.load(id, pixels: pixels, from: store)
                if image == nil { problem = "Das Bild lässt sich nicht anzeigen." }
            } catch {
                problem = message(of: error)
            }
        }
    }
}
