import GroschenCore
import SwiftUI

enum Route: Hashable {
    case receipt(String)
}

/// The pages on top of the overview.
@Observable
final class Navigator {
    var path: [Route] = []
}

struct RootView: View {
    @Environment(Store.self) private var store
    @State private var navigator = Navigator()
    @State private var capture = Capture()

    var body: some View {
        @Bindable var store = store
        NavigationStack(path: $navigator.path) {
            OverviewScreen()
                .navigationDestination(for: Route.self) { route in
                    switch route {
                    case .receipt(let id): ReceiptScreen(id: id)
                    }
                }
        }
        .modifier(CaptureHost(capture: capture))
        .environment(navigator)
        .environment(capture)
        // above the bar with the search and the plus
        .overlay(alignment: .bottom) { ToastView().padding(.bottom, Metrics.control + 16) }
        .alert("Das hat nicht geklappt", isPresented: Binding { store.failure != nil } set: { if !$0 { store.failure = nil } }) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(store.failure ?? "")
        }
        .onAppear {
            capture.dictation.transcribe = { [core = store.core] in try await core.transcribe(wav: $0) }
            store.takeIn()
            openForScreenshot()
        }
    }

    /// Launch argument for screenshots: `-open tankstelle` opens the first receipt a search finds.
    private func openForScreenshot() {
        #if DEBUG
        if let kind = UserDefaults.standard.string(forKey: "capture") {
            let receipt = UserDefaults.standard.string(forKey: "open").flatMap { store.overview(.all(search: $0)).months.first?.rows.first?.id }
            capture.start(["photo": .photo, "file": .file, "dictation": .dictation][kind] ?? .byHand, for: receipt)
        }
        guard let wanted = UserDefaults.standard.string(forKey: "open"), navigator.path.isEmpty else { return }
        let found = store.overview(.all(search: wanted)).months.first?.rows.first
        if let found { navigator.path = [.receipt(found.id)] }
        #endif
    }
}

extension Query {
    static func all(search: String = "") -> Query {
        Query(search: search, status: nil, category: nil, trip: nil, project: nil, from: nil, until: nil, attention: false)
    }
}
