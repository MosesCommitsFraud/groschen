import GroschenScan
import SwiftUI

/// The pages as they will be handed in: look, turn, crop, retake, sort, throw away.
struct ReviewScreen: View {
    @Environment(\.dismiss) private var dismiss
    let scanner: Scanner
    let start: ScanPage.ID?
    let finish: () -> Void
    @State private var current: ScanPage.ID?
    @State private var cropped: ScanPage?

    private var page: ScanPage? { scanner.pages.first { $0.id == current } ?? scanner.pages.last }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                ScrollView(.horizontal) {
                    LazyHStack(spacing: 0) {
                        ForEach(scanner.pages) { ReviewPage(page: $0).containerRelativeFrame([.horizontal, .vertical]) }
                    }
                    .scrollTargetLayout()
                }
                .scrollTargetBehavior(.paging)
                .scrollPosition(id: $current)
                .scrollIndicators(.hidden)
                if scanner.pages.count > 1 {
                    PageStrip(scanner: scanner, current: $current)
                }
            }
            .background(Color.fill)
            .overlay { if scanner.working > 0 { ProgressView().controlSize(.large) } }
            .navigationTitle(scanner.pages.count > 1 ? "Seite \((scanner.pages.firstIndex { $0.id == page?.id } ?? 0) + 1) von \(scanner.pages.count)" : "")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Zur Kamera", systemImage: "chevron.left") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fertig") {
                        dismiss()
                        finish()
                    }
                    .buttonStyle(.glassProminent)
                    .disabled(scanner.working > 0)
                }
                ToolbarItemGroup(placement: .bottomBar) {
                    Button("Zuschneiden", systemImage: "crop") { cropped = page }
                        .disabled((page?.shots.count ?? 0) != 1)
                    Spacer()
                    Button("Drehen", systemImage: "rotate.left") { if let page { Task { await change(page) { await scanner.turn(page) } } } }
                        .disabled((page?.shots.count ?? 0) != 1)
                    Spacer()
                    Button("Neu aufnehmen", systemImage: "camera") {
                        scanner.replaced = page?.id
                        dismiss()
                    }
                    Spacer()
                    Button("Löschen", systemImage: "trash", role: .destructive, action: remove)
                }
            }
            .disabled(scanner.working > 0)
        }
        .onAppear { current = start ?? scanner.pages.last?.id }
        .fullScreenCover(item: $cropped) { page in
            CropScreen(page: page) { quad in Task { await change(page) { await scanner.setCorners(quad, of: page) } } }
        }
        #if DEBUG
        .onAppear { if UserDefaults.standard.bool(forKey: "crop") { cropped = scanner.pages.last } }
        #endif
    }

    /// A page that was changed is a new one; the place stays.
    private func change(_ page: ScanPage, _ work: () async -> Void) async {
        let i = scanner.pages.firstIndex { $0.id == page.id }
        await work()
        if let i, scanner.pages.indices.contains(i) { current = scanner.pages[i].id }
    }

    private func remove() {
        guard let page, let i = scanner.pages.firstIndex(where: { $0.id == page.id }) else { return }
        withAnimation(.snappy) {
            scanner.remove(page.id)
            if scanner.pages.isEmpty { dismiss() } else { current = scanner.pages[min(i, scanner.pages.count - 1)].id }
        }
    }
}

private struct ReviewPage: View {
    let page: ScanPage

    var body: some View {
        // a long receipt fills the width and is scrolled through
        let isLong = Double(page.image.height) > Double(page.image.width) * 2.6
        VStack(spacing: 10) {
            if let problem = page.problem {
                Text(problem).font(.subheadline).foregroundStyle(.attention)
            }
            if isLong {
                ScrollView {
                    Image(decorative: page.image, scale: 1).resizable().scaledToFit().clipShape(.rect(cornerRadius: 4)).padding(.horizontal, 60)
                }
            } else {
                Image(decorative: page.image, scale: 1).resizable().scaledToFit().clipShape(.rect(cornerRadius: 4)).padding(.horizontal, Metrics.margin)
            }
        }
        .padding(.vertical, 14)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Seite")
    }
}

/// All pages small; dragged into another order.
private struct PageStrip: View {
    let scanner: Scanner
    @Binding var current: ScanPage.ID?

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 10) {
                ForEach(scanner.pages) { page in
                    StripItem(scanner: scanner, page: page, current: $current)
                }
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.vertical, 8)
        }
        .scrollIndicators(.hidden)
        .defaultScrollAnchor(.center, for: .alignment)
    }
}

private struct StripItem: View {
    let scanner: Scanner
    let page: ScanPage
    @Binding var current: ScanPage.ID?

    private var place: Int { scanner.pages.firstIndex { $0.id == page.id } ?? 0 }

    var body: some View {
        let isCurrent = page.id == current
        Button { withAnimation(.snappy) { current = page.id } } label: {
            Image(decorative: page.image, scale: 1)
                .resizable()
                .scaledToFill()
                .frame(width: 46, height: 60, alignment: .top)
                .clipShape(.rect(cornerRadius: 7))
                .padding(3)
                .overlay { RoundedRectangle(cornerRadius: 10).strokeBorder(.tint, lineWidth: isCurrent ? 2.5 : 0) }
        }
        .buttonStyle(.plain)
        .draggable(page.id.uuidString)
        .dropDestination(for: String.self) { ids, _ in _ = drop(ids) }
        .accessibilityLabel("Seite \(place + 1)")
        .accessibilityAddTraits(isCurrent ? .isSelected : [])
        .accessibilityAction(named: "Nach vorn") { shift(by: -1) }
        .accessibilityAction(named: "Nach hinten") { shift(by: 1) }
    }

    private func drop(_ ids: [String]) -> Bool {
        guard let id = ids.first.flatMap(UUID.init) else { return false }
        withAnimation(.snappy) { scanner.move(id, to: page.id) }
        return true
    }

    private func shift(by step: Int) {
        guard scanner.pages.indices.contains(place + step) else { return }
        scanner.move(page.id, to: scanner.pages[place + step].id)
    }
}

/// The four corners on the original shot, with a loupe under the finger.
private struct CropScreen: View {
    @Environment(\.dismiss) private var dismiss
    let page: ScanPage
    let apply: (Quad) -> Void
    @State private var quad: Quad
    @State private var image: CGImage?
    /// The corner that is being dragged.
    @State private var held: Int?

    init(page: ScanPage, apply: @escaping (Quad) -> Void) {
        self.page = page
        self.apply = apply
        _quad = State(initialValue: page.shots[0].quad)
    }

    var body: some View {
        NavigationStack {
            ZStack {
                if let image {
                    Corners(image: image, quad: $quad, held: $held)
                        .aspectRatio(CGFloat(image.width) / CGFloat(image.height), contentMode: .fit)
                        .padding(24)
                } else {
                    ProgressView()
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(.black)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Übernehmen", systemImage: "checkmark") {
                        apply(quad)
                        dismiss()
                    }
                }
                ToolbarItem(placement: .bottomBar) { Button("Ganzes Bild") { withAnimation(.snappy) { quad = .full } } }
            }
            .toolbarBackgroundVisibility(.hidden, for: .navigationBar, .bottomBar)
        }
        .environment(\.colorScheme, .dark)
        .task { image = await Pictures.read(page.shots[0].url, pixels: 2000) }
    }
}

private struct Corners: View {
    let image: CGImage
    @Binding var quad: Quad
    @Binding var held: Int?
    @State private var size = CGSize.zero
    @State private var from: CGPoint?
    private static let names = ["Ecke oben links", "Ecke oben rechts", "Ecke unten rechts", "Ecke unten links"]

    var body: some View {
        ZStack(alignment: .topLeading) {
            Image(decorative: image, scale: 1).resizable()
            // what will be cut off
            Rectangle().fill(.black.opacity(0.5)).mask {
                Rectangle().overlay { QuadShape(quad: quad).blendMode(.destinationOut) }.compositingGroup()
            }
            QuadShape(quad: quad).stroke(Color.scanLine, lineWidth: 2.5)
            ForEach(0..<4, id: \.self) { i in
                let p = point(i)
                Circle()
                    .fill(.white)
                    .overlay { Circle().strokeBorder(Color.scanLine, lineWidth: 3) }
                    .frame(width: 24, height: 24)
                    .opacity(held == i ? 0 : 1)
                    .frame(width: 60, height: 60)
                    .contentShape(.circle)
                    .position(p)
                    .gesture(drag(i))
                    .accessibilityElement()
                    .accessibilityLabel(Self.names[i])
                    .accessibilityAdjustableAction { way in nudge(i, outwards: way == .increment) }
            }
            if let held { Loupe(image: image, at: quad.corners[held], quad: quad, size: size).position(loupePlace(point(held))) }
        }
        .onGeometryChange(for: CGSize.self, of: \.size) { size = $0 }
    }

    private func point(_ i: Int) -> CGPoint {
        CGPoint(x: quad.corners[i].x * size.width, y: quad.corners[i].y * size.height)
    }

    /// Beside the finger, never under it and never outside the picture.
    private func loupePlace(_ p: CGPoint) -> CGPoint {
        let above = p.y - 95
        return CGPoint(x: min(max(p.x, 50), size.width - 50), y: above > 30 ? above : p.y + 105)
    }

    private func drag(_ i: Int) -> some Gesture {
        DragGesture(minimumDistance: 0)
            .onChanged { g in
                if held != i { (held, from) = (i, quad.corners[i]) }
                guard let from else { return }
                set(i, CGPoint(x: from.x + g.translation.width / size.width, y: from.y + g.translation.height / size.height))
            }
            .onEnded { _ in (held, from) = (nil, nil) }
    }

    private func set(_ i: Int, _ p: CGPoint) {
        var new = quad
        new.corners[i] = CGPoint(x: min(1, max(0, p.x)), y: min(1, max(0, p.y)))
        // crossed corners make no page
        if new.area > 0.01, new == .full || new.isPlausible(aspect: size.width / max(1, size.height)) { quad = new }
    }

    private func nudge(_ i: Int, outwards: Bool) {
        let c = quad.corners[i], step = outwards ? 0.01 : -0.01
        set(i, CGPoint(x: c.x + (c.x < 0.5 ? -step : step), y: c.y + (c.y < 0.5 ? -step : step)))
    }
}

/// The surroundings of a corner, three times as large.
private struct Loupe: View {
    let image: CGImage
    let at: CGPoint
    let quad: Quad
    let size: CGSize
    private let width: CGFloat = 96, zoom: CGFloat = 3

    var body: some View {
        ZStack(alignment: .topLeading) {
            Group {
                Image(decorative: image, scale: 1).resizable()
                QuadShape(quad: quad).stroke(Color.scanLine, lineWidth: 2)
            }
            .frame(width: size.width * zoom, height: size.height * zoom)
            .offset(x: width / 2 - at.x * size.width * zoom, y: width / 2 - at.y * size.height * zoom)
        }
        .frame(width: width, height: width, alignment: .topLeading)
        .background(.black)
        .clipShape(.circle)
        .overlay { Circle().strokeBorder(.white, lineWidth: 2.5) }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}
