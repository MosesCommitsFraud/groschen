import ImageIO
import SwiftUI

/// What is about to become a receipt, with room for a note. A small piece of glass over the other app.
struct ShareCard: View {
    enum Content {
        case loading
        case ready(SharedItems)
        case failed(String)
    }

    let content: Content
    let add: (String) -> Void
    let cancel: () -> Void
    @State private var note = ""
    @State private var isShown = false
    @FocusState private var isWriting: Bool

    var body: some View {
        ZStack(alignment: .bottom) {
            Color.black.opacity(isShown ? 0.25 : 0)
                .ignoresSafeArea()
                .contentShape(.rect)
                .onTapGesture { if isWriting { isWriting = false } else { cancel() } }
                .accessibilityHidden(true)
            if isShown {
                card.transition(.move(edge: .bottom).combined(with: .opacity))
            }
        }
        .animation(.snappy, value: isShown)
        .font(.text(.body))
        .onAppear { isShown = true }
    }

    private var card: some View {
        VStack(alignment: .leading, spacing: 18) {
            switch content {
            case .loading:
                ProgressView().frame(maxWidth: .infinity, minHeight: 56)
            case .ready(let items):
                SharedFiles(items: items)
                TextField("Notiz", text: $note, axis: .vertical)
                    .lineLimit(1...4)
                    .focused($isWriting)
            case .failed(let problem):
                Text(problem).frame(minHeight: 56)
            }
            HStack {
                Button("Abbrechen", action: cancel)
                    .foregroundStyle(.secondary)
                    .frame(minHeight: 48)
                Spacer()
                if case .ready = content {
                    Button { add(note) } label: {
                        Text("Hinzufügen")
                            .fontWeight(.semibold)
                            .foregroundStyle(.onAction)
                            .padding(.horizontal, 24)
                            .frame(minHeight: 48)
                            .background(Color.action, in: .rect(cornerRadius: Metrics.key, style: .continuous))
                    }
                }
            }
            .buttonStyle(.plain)
        }
        .padding(.top, 22)
        .padding([.horizontal, .bottom], 20)
        .glassEffect(.regular.tint(Color.paper.opacity(0.5)), in: .rect(cornerRadius: 36))
        .padding(.horizontal, 10)
        .padding(.bottom, 6)
        .accessibilityElement(children: .contain)
        .accessibilityAddTraits(.isModal)
    }
}

private struct SharedFiles: View {
    let items: SharedItems

    var body: some View {
        HStack(spacing: 14) {
            if let first = items.files.first { Thumbnail(url: items.folder.appending(path: first.path)) }
            VStack(alignment: .leading, spacing: 3) {
                Text(items.files.count == 1 ? "Neuer Beleg" : "Neuer Beleg aus \(items.files.count) Dateien").font(.text(.headline, .semibold))
                Text(items.files.map(\.name).joined(separator: ", ")).font(.text(.subheadline)).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
            }
        }
    }
}

private struct Thumbnail: View {
    let url: URL
    @State private var image: CGImage?

    var body: some View {
        Group {
            if let image {
                Image(decorative: image, scale: 1).resizable().scaledToFill()
            } else {
                Glyph.document.image.font(.text(.title2)).foregroundStyle(.secondary)
            }
        }
        .frame(width: 44, height: 56, alignment: .top)
        .clipShape(.rect(cornerRadius: 6))
        .accessibilityHidden(true)
        .task { image = await Self.read(url) }
    }

    /// Small from the start: the whole picture could be larger than the memory there is.
    @concurrent private nonisolated static func read(_ url: URL) async -> CGImage? {
        let options = [kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true, kCGImageSourceThumbnailMaxPixelSize: 240] as CFDictionary
        if let source = CGImageSourceCreateWithURL(url as CFURL, nil), let small = CGImageSourceCreateThumbnailAtIndex(source, 0, options) { return small }
        guard let page = CGPDFDocument(url as CFURL)?.page(at: 1) else { return nil }
        let box = page.getBoxRect(.cropBox), scale = 240 / max(box.width, box.height, 1)
        guard let c = CGContext(data: nil, width: Int(box.width * scale), height: Int(box.height * scale), bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return nil }
        c.setFillColor(gray: 1, alpha: 1)
        c.fill(CGRect(x: 0, y: 0, width: c.width, height: c.height))
        c.scaleBy(x: scale, y: scale)
        c.translateBy(x: -box.minX, y: -box.minY)
        c.drawPDFPage(page)
        return c.makeImage()
    }
}
