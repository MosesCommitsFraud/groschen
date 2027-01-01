@preconcurrency import AVFoundation
import SwiftUI

/// The camera, looking for a QR code and nothing else.
struct CodeScanScreen: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    let found: (String) -> Void
    @State private var state = CodeCamera.State.starting
    @State private var camera = CodeCamera()

    var body: some View {
        NavigationStack {
            ZStack {
                Color.black.ignoresSafeArea()
                switch state {
                case .starting, .running:
                    CodePreview(session: camera.session).ignoresSafeArea()
                    RoundedRectangle(cornerRadius: 32).strokeBorder(.white.opacity(0.9), lineWidth: 3).frame(width: 250, height: 250).accessibilityHidden(true)
                case .denied:
                    VStack(spacing: 16) {
                        Text("Groschen darf die Kamera nicht benutzen.")
                        Button("Einstellungen öffnen") { if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) } }.fontWeight(.semibold)
                    }
                    .foregroundStyle(.white)
                case .missing:
                    Text("Dieses Gerät hat keine Kamera.").foregroundStyle(.white)
                }
            }
            .navigationTitle("Code scannen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() } }
            }
        }
        .environment(\.colorScheme, .dark)
        .task {
            state = await camera.start()
            for await text in camera.codes {
                found(text)
                break
            }
        }
        .onDisappear { camera.stop() }
    }
}

private final class CodeCamera: NSObject, AVCaptureMetadataOutputObjectsDelegate {
    enum State { case starting, running, denied, missing }

    nonisolated(unsafe) let session = AVCaptureSession()
    let codes: AsyncStream<String>
    private nonisolated let pass: AsyncStream<String>.Continuation
    private nonisolated let queue = DispatchQueue(label: "code")

    override init() {
        (codes, pass) = AsyncStream.makeStream(bufferingPolicy: .bufferingNewest(1))
    }

    func start() async -> State {
        guard let camera = AVCaptureDevice.default(for: .video) else { return .missing }
        guard await AVCaptureDevice.requestAccess(for: .video) else { return .denied }
        guard let input = try? AVCaptureDeviceInput(device: camera), session.canAddInput(input) else { return .missing }
        let output = AVCaptureMetadataOutput()
        session.addInput(input)
        session.addOutput(output)
        output.setMetadataObjectsDelegate(self, queue: queue)
        output.metadataObjectTypes = [.qr]
        queue.async { [session] in session.startRunning() }
        return .running
    }

    func stop() {
        pass.finish()
        queue.async { [session] in session.stopRunning() }
    }

    nonisolated func metadataOutput(_ output: AVCaptureMetadataOutput, didOutput objects: [AVMetadataObject], from connection: AVCaptureConnection) {
        for case let code as AVMetadataMachineReadableCodeObject in objects {
            if let text = code.stringValue { pass.yield(text) }
        }
    }
}

private struct CodePreview: UIViewRepresentable {
    final class Layered: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
    }

    let session: AVCaptureSession

    func makeUIView(context: Context) -> Layered {
        let view = Layered()
        if let layer = view.layer as? AVCaptureVideoPreviewLayer {
            layer.session = session
            layer.videoGravity = .resizeAspectFill
        }
        return view
    }

    func updateUIView(_ view: Layered, context: Context) {}
}
