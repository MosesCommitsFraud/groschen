import LocalAuthentication
import SwiftUI

/// Optional: nobody who is handed the unlocked iPhone sees the receipts.
enum AppLock {
    static let key = "lock"

    /// "Face ID"; nil where the iPhone has neither that nor a passcode.
    static var name: String? {
        let context = LAContext()
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return nil }
        return switch context.biometryType {
        case .faceID: "Face ID"
        case .touchID: "Touch ID"
        default: "Code"
        }
    }

    static func open() async -> Bool {
        let context = LAContext()
        // without a passcode there is nothing to ask for; better in than out for good
        guard context.canEvaluatePolicy(.deviceOwnerAuthentication, error: nil) else { return true }
        return (try? await context.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: "Deine Ausgaben ansehen")) ?? false
    }
}

/// Covers the app while it is locked, and in the app switcher. In a window of its own: a sheet that was open would lie
/// over anything that belongs to the page.
struct LockCover: ViewModifier {
    @Environment(\.scenePhase) private var phase
    @Environment(Store.self) private var store
    @AppStorage(AppLock.key) private var isOn = false
    @State private var isLocked = UserDefaults.standard.bool(forKey: AppLock.key)
    @State private var isAsking = false
    @State private var window = CoverWindow()

    func body(content: Content) -> some View {
        content
            .onChange(of: phase, initial: true) { _, now in
                switch now {
                case .background: isLocked = isOn
                case .active: if isOn, isLocked { Task { await unlock() } }
                default: break
                }
                cover()
            }
            .onChange(of: isLocked) { cover() }
            .onChange(of: isOn) { store.leaveSnapshot() }
    }

    private func cover() {
        window.show(isOn && (isLocked || phase != .active), isLocked: isLocked) { Task { await unlock() } }
    }

    private func unlock() async {
        guard !isAsking else { return }
        isAsking = true
        if await AppLock.open() { isLocked = false }
        isAsking = false
    }
}

private final class CoverWindow {
    private var window: UIWindow?

    func show(_ isShown: Bool, isLocked: Bool, unlock: @escaping () -> Void) {
        guard isShown else {
            window?.isHidden = true
            window = nil
            return
        }
        if window == nil, let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first {
            let new = UIWindow(windowScene: scene)
            new.windowLevel = .alert + 1
            new.overrideUserInterfaceStyle = Appearance.current.style
            window = new
        }
        window?.rootViewController = UIHostingController(rootView: LockedScreen(isLocked: isLocked, unlock: unlock))
        window?.isHidden = false
    }
}

private struct LockedScreen: View {
    let isLocked: Bool
    let unlock: () -> Void

    var body: some View {
        ZStack {
            Color.paper.ignoresSafeArea()
            if isLocked { Button("Entsperren", action: unlock).buttonStyle(.big).padding(.horizontal, 60) }
        }
    }
}
