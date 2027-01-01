import AVFoundation
import GroschenScan
import PhotosUI
import SwiftUI

/// The camera for receipts: finds the page, shoots by itself, and takes as many pages as there are.
struct ScanScreen: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var scene
    @Environment(Store.self) private var store
    /// Adds to this receipt instead of making a new one.
    let receipt: String?
    /// Called with the id once the pages are handed in.
    let done: (String) -> Void
    @State private var scanner = Scanner()
    @State private var reviewed: ReviewStart?
    @State private var asksToDiscard = false

    var body: some View {
        VStack(spacing: 0) {
            ScanTopBar(scanner: scanner) {
                if scanner.pages.isEmpty && scanner.parts.isEmpty { close() } else { asksToDiscard = true }
            }
            .confirmationDialog("Aufnahmen verwerfen?", isPresented: $asksToDiscard) {
                Button("Verwerfen", role: .destructive, action: close)
            }
            Finder(scanner: scanner)
                .frame(maxHeight: .infinity)
            ScanControls(scanner: scanner, review: { reviewed = ReviewStart(id: scanner.pages.last?.id) }, finish: finish)
        }
        .background(.black)
        .environment(\.colorScheme, .dark)
        .statusBarHidden()
        .task { await scanner.start() }
        .onChange(of: scene) { _, now in
            switch now {
            case .active: if reviewed == nil { Task { await scanner.start() } }
            case .background: scanner.pause()
            default: break
            }
        }
        .onDisappear { scanner.pause() }
        .fullScreenCover(item: $reviewed, onDismiss: { Task { await scanner.start() } }) { start in
            ReviewScreen(scanner: scanner, start: start.id, finish: finish)
                .onAppear { scanner.pause() }
        }
        .sensoryFeedback(.impact(weight: .medium), trigger: scanner.flashes)
        .onAppear { UIApplication.shared.isIdleTimerDisabled = true }
        .onDisappear { UIApplication.shared.isIdleTimerDisabled = false }
        #if DEBUG
        .task(id: scanner.pages.count) {
            // launch arguments for trying out: open the pages after the first shot, or hand in after so many
            let wanted = UserDefaults.standard.integer(forKey: "finish")
            if wanted > 0, scanner.pages.count >= wanted { finish() }
            let shown = UserDefaults.standard.integer(forKey: "review")
            if shown > 0, scanner.pages.count >= shown, reviewed == nil { reviewed = ReviewStart(id: scanner.pages.last?.id) }
        }
        #endif
    }

    private func close() {
        scanner.discard()
        dismiss()
    }

    private func finish() {
        let id = receipt ?? store.core.newId()
        if store.attempt({ try scanner.handIn(to: store.inbox, id: id, receipt: receipt) }) {
            done(id)
            dismiss()
        }
    }
}

private struct ReviewStart: Identifiable {
    let id: ScanPage.ID?
}

private struct ScanTopBar: View {
    let scanner: Scanner
    let close: () -> Void

    var body: some View {
        HStack(spacing: 12) {
            GlassIcon(title: "Schließen", icon: "xmark", action: close)
            Spacer()
            if scanner.source.hasLight {
                GlassIcon(title: scanner.light ? "Licht aus" : "Licht an", icon: scanner.light ? "flashlight.on.fill" : "flashlight.off.fill", isOn: scanner.light) {
                    scanner.setLight(!scanner.light)
                }
            }
            Button {
                scanner.isAutomatic.toggle()
            } label: {
                Text(scanner.isAutomatic ? "Automatisch" : "Manuell")
                    .font(.subheadline.weight(.medium))
                    .contentTransition(.interpolate)
                    .padding(.horizontal, 16)
                    .frame(height: 44)
                    .contentShape(.capsule)
            }
            .buttonStyle(.plain)
            .glassEffect(.regular.interactive(), in: .capsule)
            .accessibilityLabel("Auslöser")
            .accessibilityValue(scanner.isAutomatic ? "Automatisch" : "Manuell")
        }
        .foregroundStyle(.white)
        .padding(.horizontal, Metrics.margin)
        .padding(.vertical, 10)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .animation(.snappy, value: scanner.isAutomatic)
    }
}

/// A round button of glass.
struct GlassIcon: View {
    let title: String
    let icon: String
    var isOn = false
    var size: CGFloat = 44
    let action: () -> Void

    var body: some View {
        Button(title, systemImage: icon, action: action)
            .labelStyle(.iconOnly)
            .font(.body.weight(.medium))
            .foregroundStyle(isOn ? AnyShapeStyle(.onAccent) : AnyShapeStyle(.primary))
            .frame(width: size, height: size)
            .contentShape(.circle)
            .buttonStyle(.plain)
            .glassEffect(isOn ? .regular.tint(.accentColor).interactive() : .regular.interactive(), in: .circle)
    }
}

/// The picture of the camera with what was found on it.
private struct Finder: View {
    let scanner: Scanner

    var body: some View {
        switch scanner.phase {
        case .denied:
            ScanMessage(text: "Groschen darf die Kamera nicht benutzen.", button: "Einstellungen öffnen") {
                if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
            }
        case .broken(let text):
            ScanMessage(text: text, button: nil) {}
        case .starting, .running:
            ZStack {
                if let session = scanner.source.session {
                    CameraPreview(session: session)
                } else if let picture = scanner.picture {
                    Image(decorative: picture, scale: 1).resizable()
                }
                OutlineView(outline: scanner.outline, progress: scanner.progress)
                FlashView(flashes: scanner.flashes)
            }
            .aspectRatio(scanner.aspect, contentMode: .fit)
            .clipShape(.rect(cornerRadius: 20))
            .contentShape(.rect)
            .onGeometryChange(for: CGSize.self, of: \.size) { size = $0 }
            .onTapGesture { at in
                guard size.width > 0 else { return }
                scanner.source.focus(at: CGPoint(x: at.x / size.width, y: at.y / size.height))
            }
            .overlay(alignment: .bottom) { HintView(scanner: scanner).padding(.bottom, 18) }
            .accessibilityElement(children: .contain)
            .accessibilityLabel("Kamerabild")
        }
    }

    @State private var size = CGSize.zero
}

private struct ScanMessage: View {
    let text: String
    let button: String?
    let action: () -> Void

    var body: some View {
        VStack(spacing: 18) {
            Text(text).multilineTextAlignment(.center)
            if let button {
                Button(button, action: action).fontWeight(.medium).tint(.accentColor)
            }
        }
        .foregroundStyle(.white)
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

private struct CameraPreview: UIViewRepresentable {
    let session: AVCaptureSession

    final class Layer: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
        var preview: AVCaptureVideoPreviewLayer { layer as! AVCaptureVideoPreviewLayer }
    }

    func makeUIView(context: Context) -> Layer {
        let view = Layer()
        view.preview.session = session
        view.preview.videoGravity = .resizeAspectFill
        return view
    }

    func updateUIView(_ view: Layer, context: Context) {}
}

/// Lies on the page and fills up while it is held still.
private struct OutlineView: View {
    let outline: Quad?
    let progress: Double

    var body: some View {
        ZStack {
            if let outline {
                QuadShape(quad: outline).fill(Color.scanLine.opacity(0.14 + 0.16 * progress))
                QuadShape(quad: outline).stroke(Color.scanLine.opacity(0.55), style: StrokeStyle(lineWidth: 3, lineJoin: .round))
                QuadShape(quad: outline).trim(from: 0, to: progress).stroke(Color.scanLine, style: StrokeStyle(lineWidth: 5, lineCap: .round, lineJoin: .round))
            }
        }
        .animation(.linear(duration: 0.12), value: outline)
        .animation(.linear(duration: 0.12), value: progress)
        .accessibilityHidden(true)
    }
}

extension Color {
    /// Seen against paper as well as against a dark table.
    static let scanLine = Color(red: 0x3F / 255, green: 0xA3 / 255, blue: 0x85 / 255)
}

struct QuadShape: Shape {
    var quad: Quad

    var animatableData: AnimatablePair<AnimatablePair<CGPoint.AnimatableData, CGPoint.AnimatableData>, AnimatablePair<CGPoint.AnimatableData, CGPoint.AnimatableData>> {
        get { .init(.init(quad.topLeft.animatableData, quad.topRight.animatableData), .init(quad.bottomRight.animatableData, quad.bottomLeft.animatableData)) }
        set {
            quad.topLeft.animatableData = newValue.first.first
            quad.topRight.animatableData = newValue.first.second
            quad.bottomRight.animatableData = newValue.second.first
            quad.bottomLeft.animatableData = newValue.second.second
        }
    }

    nonisolated func path(in rect: CGRect) -> Path {
        var p = Path()
        p.addLines(quad.corners.map { CGPoint(x: rect.minX + $0.x * rect.width, y: rect.minY + $0.y * rect.height) })
        p.closeSubpath()
        return p
    }
}

private struct FlashView: View {
    @Environment(\.accessibilityReduceMotion) private var calm
    let flashes: Int
    @State private var strength = 0.0

    var body: some View {
        Color.white
            .opacity(strength)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .onChange(of: flashes) {
                strength = calm ? 0.25 : 0.7
                withAnimation(.easeOut(duration: 0.35)) { strength = 0 }
            }
    }
}

/// One line on the picture, only when something has to be done.
private struct HintView: View {
    let scanner: Scanner

    private var text: String? {
        if let problem = scanner.pages.last?.problem, scanner.hint == nil, scanner.progress == 0, scanner.parts.isEmpty { return problem }
        return switch scanner.hint {
        case .closer: "Näher"
        case .light: "Mehr Licht"
        case .glare: "Spiegelung: etwas kippen"
        case .still: "Ruhig halten"
        case .long: "Zu lang? Oben anfangen, es geht in Teilen"
        case .onward: "Langsam weiter nach unten"
        case .back: "Ein Stück zurück"
        case nil: nil
        }
    }

    var body: some View {
        ZStack {
            if let text {
                Text(text)
                    .font(.subheadline.weight(.medium))
                    .multilineTextAlignment(.center)
                    .foregroundStyle(.white)
                    .padding(.horizontal, 18)
                    .padding(.vertical, 10)
                    .glassEffect(.regular, in: .rect(cornerRadius: 22))
                    .padding(.horizontal, 16)
                    .transition(.opacity)
                    .id(text)
            }
        }
        .animation(.easeInOut(duration: 0.2), value: text)
        .onChange(of: text) { _, now in
            if let now { AccessibilityNotification.Announcement(now).post() }
        }
    }
}

/// Pages on the left, shutter in the middle, finish on the right.
private struct ScanControls: View {
    let scanner: Scanner
    let review: () -> Void
    let finish: () -> Void

    var body: some View {
        HStack {
            ZStack(alignment: .leading) {
                // keeps the shutter in the middle whatever is beside it
                Color.clear
                if scanner.pages.isEmpty && scanner.working == 0 {
                    LibraryButton(scanner: scanner)
                } else {
                    PagesButton(scanner: scanner, action: review)
                }
            }
            Shutter(isBusy: scanner.isShooting) { Task { await scanner.shoot() } }
                .disabled(scanner.phase != .running)
            ZStack(alignment: .trailing) {
                Color.clear
                if !scanner.parts.isEmpty {
                    // the end of a long receipt is noticed, but the rest may not matter
                    FinishButton(title: "Reicht so", icon: "checkmark", isProminent: false) { scanner.finishParts() }
                } else if !scanner.pages.isEmpty || scanner.working > 0 {
                    FinishButton(title: "Fertig", icon: "checkmark", isProminent: true, action: finish)
                        .disabled(scanner.working > 0 || scanner.isShooting)
                }
            }
        }
        .foregroundStyle(.white)
        .frame(height: 84)
        .padding(.horizontal, Metrics.margin + 4)
        .padding(.top, 22)
        .padding(.bottom, 14)
        .animation(.snappy, value: scanner.pages.count)
        .animation(.snappy, value: scanner.parts.count)
    }
}

private struct Shutter: View {
    let isBusy: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                Circle().strokeBorder(.white, lineWidth: 4)
                Circle().fill(.white).padding(8).scaleEffect(isBusy ? 0.85 : 1)
            }
            .frame(width: 76, height: 76)
            .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .animation(.snappy(duration: 0.15), value: isBusy)
        .accessibilityLabel("Aufnehmen")
    }
}

private struct LibraryButton: View {
    let scanner: Scanner
    @State private var picked: [PhotosPickerItem] = []

    var body: some View {
        PhotosPicker(selection: $picked, maxSelectionCount: 20, selectionBehavior: .ordered, matching: .images) {
            Image(systemName: "photo.on.rectangle")
                .font(.title3.weight(.medium))
                .frame(width: Metrics.control, height: Metrics.control)
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .glassEffect(.regular.interactive(), in: .circle)
        .accessibilityLabel("Aus der Mediathek")
        .onChange(of: picked) { _, now in
            guard !now.isEmpty else { return }
            picked = []
            Task {
                var all: [Data] = []
                for item in now {
                    if let data = try? await item.loadTransferable(type: Data.self) { all.append(data) }
                }
                await scanner.take(all)
            }
        }
    }
}

private struct PagesButton: View {
    let scanner: Scanner
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                if let image = scanner.pages.last?.image {
                    Image(decorative: image, scale: 1)
                        .resizable()
                        .scaledToFill()
                        .frame(width: 54, height: 66, alignment: .top)
                        .clipShape(.rect(cornerRadius: 9))
                        .id(scanner.pages.last?.id)
                        .transition(.scale(scale: 1.6).combined(with: .opacity))
                } else {
                    RoundedRectangle(cornerRadius: 9).fill(.white.opacity(0.14)).frame(width: 54, height: 66)
                }
                if scanner.working > 0 { ProgressView().tint(.white) }
            }
            .overlay(alignment: .topTrailing) {
                if scanner.pages.count > 1 {
                    Text(scanner.pages.count, format: .number)
                        .font(.caption.weight(.semibold))
                        .monospacedDigit()
                        .foregroundStyle(.black)
                        .padding(.horizontal, 6)
                        .frame(minWidth: 22, minHeight: 22)
                        .background(.white, in: .capsule)
                        .offset(x: 8, y: -8)
                }
            }
        }
        .buttonStyle(.plain)
        .disabled(scanner.pages.isEmpty)
        .accessibilityLabel(scanner.pages.count == 1 ? "1 Seite ansehen" : "\(scanner.pages.count) Seiten ansehen")
    }
}

struct FinishButton: View {
    @Environment(\.isEnabled) private var isEnabled
    let title: String
    let icon: String
    let isProminent: Bool
    let action: () -> Void

    var body: some View {
        Button(title, action: action)
            .font(.body.weight(.semibold))
            .foregroundStyle(isProminent ? AnyShapeStyle(.onAccent) : AnyShapeStyle(.primary))
            .lineLimit(1)
            .fixedSize()
            .padding(.horizontal, 20)
            .frame(height: Metrics.control)
            .contentShape(.capsule)
            .buttonStyle(.plain)
            .glassEffect(isProminent ? .regular.tint(.accentColor).interactive() : .regular.interactive(), in: .capsule)
            .opacity(isEnabled ? 1 : 0.5)
            .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }
}
