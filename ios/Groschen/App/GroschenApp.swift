import SwiftUI

@main
struct GroschenApp: App {
    @State private var session = Session()

    var body: some Scene {
        WindowGroup {
            StartView()
                .environment(session)
        }
    }
}

/// The own receipts, or the preview in their place.
@Observable
final class Session {
    private(set) var store: Result<Store, any Error>

    init() {
        // launch argument for screenshots: -demo YES
        store = UserDefaults.standard.bool(forKey: "demo") ? Result { try Store.demo() } : Result { try Store.open() }
    }

    func startPreview() { store = Result { try Store.demo() } }
    func endPreview() { store = Result { try Store.open() } }
}

private struct StartView: View {
    @Environment(Session.self) private var session

    var body: some View {
        switch session.store {
        case .success(let store):
            RootView()
                .environment(store)
                .id(ObjectIdentifier(store))
        case .failure(let error):
            // never start empty over receipts that could not be read
            ContentUnavailableView("Die Belege lassen sich nicht öffnen", systemImage: "exclamationmark.triangle", description: Text(message(of: error)))
        }
    }
}
