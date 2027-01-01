import AVFoundation
import CoreImage
import GroschenScan

/// A picture from the camera, upright.
nonisolated struct Frame: @unchecked Sendable {
    let image: CIImage
    /// Where the page is, if the source knows it: on the staged table.
    var quad: Quad?
    var aspect: CGFloat { image.extent.width / image.extent.height }
}

nonisolated enum CameraError: LocalizedError {
    case none, denied, failed

    var errorDescription: String? {
        switch self {
        case .none: "Es gibt keine Kamera."
        case .denied: "Groschen darf die Kamera nicht benutzen."
        case .failed: "Die Kamera hat kein Bild geliefert."
        }
    }
}

/// Where the pictures come from: the camera, or in the simulator a table with sample receipts.
protocol FrameSource: AnyObject {
    /// Only the latest: whoever is slow misses pictures instead of falling behind.
    var frames: AsyncStream<Frame> { get }
    /// What the preview layer shows; nil = the frames are shown themselves.
    var session: AVCaptureSession? { get }
    var hasLight: Bool { get }
    func start() async throws
    func stop()
    /// A picture in full size, upright, as JPEG.
    func shoot() async throws -> Data
    func setLight(_ on: Bool)
    func focus(at point: CGPoint)
}

final class Camera: FrameSource {
    let frames: AsyncStream<Frame>
    private let eye: Eye

    init() {
        let (stream, pass) = AsyncStream.makeStream(of: Frame.self, bufferingPolicy: .bufferingNewest(1))
        frames = stream
        eye = Eye(pass: pass)
    }

    var session: AVCaptureSession? { eye.session }
    var hasLight: Bool { eye.device?.hasTorch ?? false }

    func start() async throws {
        guard await AVCaptureDevice.requestAccess(for: .video) else { throw CameraError.denied }
        try await eye.start()
    }

    func stop() { eye.stop() }
    func setLight(_ on: Bool) { eye.setLight(on) }
    func focus(at point: CGPoint) { eye.focus(at: point) }

    func shoot() async throws -> Data {
        try await eye.shoot()
    }
}

/// Everything that touches the session happens on its queue.
private nonisolated final class Eye: NSObject, AVCaptureVideoDataOutputSampleBufferDelegate, AVCapturePhotoCaptureDelegate, @unchecked Sendable {
    let session = AVCaptureSession()
    /// Two lenses that change over by themselves where there are two: till receipts are held close.
    let device = AVCaptureDevice.default(.builtInDualWideCamera, for: .video, position: .back) ?? AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back)
    private let pass: AsyncStream<Frame>.Continuation
    private let queue = DispatchQueue(label: "camera")
    private let photo = AVCapturePhotoOutput()
    private let video = AVCaptureVideoDataOutput()
    private var isReady = false
    private var waiting: CheckedContinuation<Data, any Error>?

    init(pass: AsyncStream<Frame>.Continuation) {
        self.pass = pass
    }

    func start() async throws {
        try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, any Error>) in
            queue.async {
                do {
                    try self.prepare()
                    self.session.startRunning()
                    done.resume()
                } catch {
                    done.resume(throwing: error)
                }
            }
        }
    }

    private func prepare() throws {
        guard !isReady else { return }
        guard let device else { throw CameraError.none }
        session.beginConfiguration()
        defer { session.commitConfiguration() }
        session.sessionPreset = .photo
        let input = try AVCaptureDeviceInput(device: device)
        guard session.canAddInput(input), session.canAddOutput(photo), session.canAddOutput(video) else { throw CameraError.failed }
        session.addInput(input)
        session.addOutput(photo)
        session.addOutput(video)
        video.alwaysDiscardsLateVideoFrames = true
        video.setSampleBufferDelegate(self, queue: queue)
        photo.maxPhotoQualityPrioritization = .balanced
        for output in [photo, video] as [AVCaptureOutput] {
            if let c = output.connection(with: .video), c.isVideoRotationAngleSupported(90) { c.videoRotationAngle = 90 }
        }
        try device.lockForConfiguration()
        // the ultra wide lens is only for what is too close for the other one
        if let first = device.virtualDeviceSwitchOverVideoZoomFactors.first { device.videoZoomFactor = CGFloat(first.doubleValue) }
        if device.isFocusModeSupported(.continuousAutoFocus) { device.focusMode = .continuousAutoFocus }
        if device.isAutoFocusRangeRestrictionSupported { device.autoFocusRangeRestriction = .near }
        if device.isExposureModeSupported(.continuousAutoExposure) { device.exposureMode = .continuousAutoExposure }
        device.unlockForConfiguration()
        isReady = true
    }

    func stop() {
        queue.async {
            self.session.stopRunning()
            self.answer(.failure(CameraError.failed))
        }
    }

    func setLight(_ on: Bool) {
        queue.async {
            guard let device = self.device, device.hasTorch, device.isTorchAvailable, (try? device.lockForConfiguration()) != nil else { return }
            // full power would only shine on the paper
            if on { try? device.setTorchModeOn(level: 0.4) } else { device.torchMode = .off }
            device.unlockForConfiguration()
        }
    }

    func focus(at point: CGPoint) {
        queue.async {
            guard let device = self.device, (try? device.lockForConfiguration()) != nil else { return }
            // the sensor lies on its side
            let p = CGPoint(x: point.y, y: 1 - point.x)
            if device.isFocusPointOfInterestSupported { device.focusPointOfInterest = p }
            if device.isFocusModeSupported(.continuousAutoFocus) { device.focusMode = .continuousAutoFocus }
            if device.isExposurePointOfInterestSupported { device.exposurePointOfInterest = p }
            if device.isExposureModeSupported(.continuousAutoExposure) { device.exposureMode = .continuousAutoExposure }
            device.unlockForConfiguration()
        }
    }

    func shoot() async throws -> Data {
        try await withCheckedThrowingContinuation { done in
            queue.async {
                guard self.session.isRunning, self.waiting == nil else { return done.resume(throwing: CameraError.failed) }
                self.waiting = done
                let settings = AVCapturePhotoSettings(format: [AVVideoCodecKey: AVVideoCodecType.jpeg])
                settings.photoQualityPrioritization = .balanced
                self.photo.capturePhoto(with: settings, delegate: self)
            }
        }
    }

    private func answer(_ result: Result<Data, any Error>) {
        waiting?.resume(with: result)
        waiting = nil
    }

    func photoOutput(_ output: AVCapturePhotoOutput, didFinishProcessingPhoto photo: AVCapturePhoto, error: (any Error)?) {
        let data = photo.fileDataRepresentation()
        queue.async { self.answer(data.map { .success($0) } ?? .failure(error ?? CameraError.failed)) }
    }

    func captureOutput(_ output: AVCaptureOutput, didOutput sampleBuffer: CMSampleBuffer, from connection: AVCaptureConnection) {
        guard let buffer = sampleBuffer.imageBuffer else { return }
        pass.yield(Frame(image: CIImage(cvPixelBuffer: buffer)))
    }
}
