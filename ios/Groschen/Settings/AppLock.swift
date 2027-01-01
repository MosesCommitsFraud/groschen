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

/// Covers the app while it is locked, and in the app switcher.
struct LockCover: ViewModifier {
    @Environment(\.scenePhase) private var phase
    @AppStorage(AppLock.key) private var isOn = false
    @State private var isLocked = UserDefaults.standard.bool(forKey: AppLock.key)
    @State private var isAsking = false

    func body(content: Content) -> some View {
        content
            .overlay {
                if isOn, isLocked || phase != .active {
                    LockedScreen(isLocked: isLocked) { Task { await unlock() } }
                }
            }
            .onChange(of: phase, initial: true) { _, now in
                switch now {
                case .background: isLocked = isOn
                case .active: if isOn, isLocked { Task { await unlock() } }
                default: break
                }
            }
    }

    private func unlock() async {
        guard !isAsking else { return }
        isAsking = true
        if await AppLock.open() { isLocked = false }
        isAsking = false
    }
}

private struct LockedScreen: View {
    let isLocked: Bool
    let unlock: () -> Void

    var body: some View {
        ZStack {
            Color(uiColor: .systemBackground).ignoresSafeArea()
            if isLocked {
                Button("Entsperren", action: unlock).fontWeight(.medium).frame(minHeight: 48)
            }
        }
    }
}
