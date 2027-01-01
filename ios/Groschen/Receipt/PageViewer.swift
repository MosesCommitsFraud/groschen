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
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", glyph: .close, role: .cancel) { dismiss() } }
            }
        }
        .onAppear { current = start }
    }
}

/// The pages above the fields, so that one can read off what is to be entered.
struct PagesPane: View {
    let pages: [String]

    var body: some View {
        // the pages take their size from the room there is and must not give it one
        GeometryReader { room in
            ScrollView(.horizontal) {
                HStack(spacing: 0) {
                    ForEach(pages, id: \.self) { ZoomablePage(id: $0, isLegible: true).frame(width: room.size.width, height: room.size.height) }
                }
                .scrollTargetLayout()
            }
            .scrollTargetBehavior(.paging)
            .scrollDisabled(pages.count == 1)
        }
        .clipShape(.rect(cornerRadius: Metrics.picture, style: .continuous))
        .padding(.horizontal, Metrics.edge)
    }
}

private struct ZoomablePage: View {
    @Environment(Store.self) private var store
    let id: String
    var isLegible = false
    @State private var image: CGImage?
    @State private var problem: String?

    var body: some View {
        ZStack {
            if let image {
                ZoomView(image: image, isLegible: isLegible)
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
    /// Begins with the full width instead of the whole picture, and stays where it is when its room changes.
    var isLegible = false

    func makeUIView(context: Context) -> ZoomScrollView { ZoomScrollView(image: image, margin: margin, isLegible: isLegible) }
    func updateUIView(_ view: ZoomScrollView, context: Context) {}
}

final class ZoomScrollView: UIScrollView, UIScrollViewDelegate {
    private let picture: UIImageView
    private let margin: CGFloat
    private let isLegible: Bool
    private var fitted = CGSize.zero

    init(image: CGImage, margin: CGFloat, isLegible: Bool) {
        (self.margin, self.isLegible) = (margin, isLegible)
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
            let before = fitted
            fitted = bounds.size
            let room = bounds.inset(by: safeAreaInsets).insetBy(dx: margin, dy: margin).size
            minimumZoomScale = min(room.width / size.width, room.height / size.height)
            // a long receipt is only legible at the full width or more
            maximumZoomScale = max(minimumZoomScale * 6, bounds.width / size.width * 3)
            if !isLegible {
                zoomScale = minimumZoomScale
            } else if before == .zero {
                zoomScale = max(minimumZoomScale, bounds.width / size.width)
                contentOffset = .zero
            } else {
                // the keyboard came or went: the same place stays in the middle
                zoomScale = max(minimumZoomScale, zoomScale)
                let last = max(0, contentSize.height - bounds.height)
                contentOffset.y = min(last, max(0, contentOffset.y + (before.height - bounds.height) / 2))
            }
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
