import SwiftUI
import UIKit

/// The pages of a receipt on the whole screen, to zoom into.
struct PageViewer: View {
    @Environment(\.dismiss) private var dismiss
    let pages: [String]
    let start: String
    @State private var current: String?

    var body: some View {
        NavigationStack {
            ScrollView(.horizontal) {
                LazyHStack(spacing: 0) {
                    ForEach(pages, id: \.self) { ZoomablePage(id: $0).containerRelativeFrame([.horizontal, .vertical]) }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.paging)
            .scrollPosition(id: $current)
            .scrollIndicators(.hidden)
            .ignoresSafeArea()
            .navigationTitle(pages.count > 1 ? "\((pages.firstIndex(of: current ?? start) ?? 0) + 1) von \(pages.count)" : "")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() } }
            }
        }
        .onAppear { current = start }
    }
}

private struct ZoomablePage: View {
    @Environment(Store.self) private var store
    let id: String
    @State private var image: CGImage?
    @State private var problem: String?

    var body: some View {
        ZStack {
            if let image {
                ZoomView(image: image)
            } else if let problem {
                Text(problem).foregroundStyle(.secondary).padding(40)
            } else {
                ProgressView()
            }
        }
        .task(id: id) {
            do { image = try await Pictures.load(id, pixels: 4000, from: store) } catch { problem = message(of: error) }
        }
    }
}

/// The whole picture first; two fingers or a double tap bring it closer.
struct ZoomView: UIViewRepresentable {
    let image: CGImage
    var margin: CGFloat = 0

    func makeUIView(context: Context) -> ZoomScrollView { ZoomScrollView(image: image, margin: margin) }
    func updateUIView(_ view: ZoomScrollView, context: Context) {}
}

final class ZoomScrollView: UIScrollView, UIScrollViewDelegate {
    private let picture: UIImageView
    private let margin: CGFloat
    private var fitted = CGSize.zero

    init(image: CGImage, margin: CGFloat) {
        self.margin = margin
        picture = UIImageView(image: UIImage(cgImage: image))
        super.init(frame: .zero)
        delegate = self
        showsVerticalScrollIndicator = false
        showsHorizontalScrollIndicator = false
        contentInsetAdjustmentBehavior = .never
        addSubview(picture)
        let twice = UITapGestureRecognizer(target: self, action: #selector(tappedTwice))
        twice.numberOfTapsRequired = 2
        addGestureRecognizer(twice)
        isAccessibilityElement = true
        accessibilityLabel = "Seite des Belegs"
        accessibilityTraits = .image
    }

    required init?(coder: NSCoder) { nil }

    override func layoutSubviews() {
        super.layoutSubviews()
        if bounds.size != fitted, bounds.width > 0, let size = picture.image?.size {
            fitted = bounds.size
            let room = bounds.inset(by: safeAreaInsets).insetBy(dx: margin, dy: margin).size
            minimumZoomScale = min(room.width / size.width, room.height / size.height)
            // a long receipt is only legible at the full width or more
            maximumZoomScale = max(minimumZoomScale * 6, bounds.width / size.width * 3)
            zoomScale = minimumZoomScale
        }
        centre()
    }

    private func centre() {
        let (w, h) = (max(0, (bounds.width - contentSize.width) / 2), max(0, (bounds.height - contentSize.height) / 2))
        contentInset = UIEdgeInsets(top: h, left: w, bottom: h, right: w)
    }

    func viewForZooming(in scrollView: UIScrollView) -> UIView? { picture }
    func scrollViewDidZoom(_ scrollView: UIScrollView) {
        centre()
        accessibilityValue = zoomScale > minimumZoomScale * 1.05 ? "Vergrößert" : nil
    }

    @objc private func tappedTwice(_ tap: UITapGestureRecognizer) {
        guard zoomScale <= minimumZoomScale * 1.05 else { return setZoomScale(minimumZoomScale, animated: true) }
        let scale = max(bounds.width / (picture.image?.size.width ?? 1), minimumZoomScale * 2.5)
        let at = tap.location(in: picture)
        zoom(to: CGRect(x: at.x - bounds.width / scale / 2, y: at.y - bounds.height / scale / 2, width: bounds.width / scale, height: bounds.height / scale), animated: true)
    }
}
