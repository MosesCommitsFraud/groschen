import GroschenCore
import SwiftUI

enum Route: Hashable {
    case receipt(String)
    case trips
    case trip(String)
    case settings
    case licences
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
        NavigationStack(path: $navigator.path) {
            OverviewScreen()
                .navigationDestination(for: Route.self) { route in
                    switch route {
                    case .receipt(let id): ReceiptScreen(id: id).id(id)
                    case .trips: TripsScreen()
                    case .trip(let id): TripScreen(id: id)
                    case .settings: SettingsScreen()
                    case .licences: LicencesScreen()
                    }
                }
        }
        .modifier(CaptureHost(capture: capture))
        .environment(navigator)
        .environment(capture)
        // above the bar with the search and the plus
        .overlay(alignment: .bottom) { ToastView().padding(.bottom, Metrics.control + 16) }
        .onChange(of: QuickStart.shared.wanted, initial: true) { _, wanted in
            guard let wanted else { return }
            QuickStart.shared.wanted = nil
            capture.start(wanted == .scan ? .photo : .dictation)
        }
        .onAppear {
            Questions.shared.open = { [navigator] in navigator.path = [$0] }
            capture.dictation.transcribe = { [core = store.core] in try await core.transcribe(wav: $0) }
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
        switch UserDefaults.standard.string(forKey: "page") {
        case "trips": navigator.path = [.trips]
        case "trip": navigator.path = [.trips, .trip(store.trips[0].id)]
        case "settings": navigator.path = [.settings]
        case "licences": navigator.path = [.settings, .licences]
        default: break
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
