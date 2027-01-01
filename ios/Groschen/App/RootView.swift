import GroschenCore
import SwiftUI

enum Route: Hashable {
    case receipt(String)
    case trips
    case trip(String)
    case licences
}

/// Which of the three pages is open, and what lies on top of each.
@Observable
final class Navigator {
    enum Page { case receipts, entry, settings }

    var page = Page.entry
    var paths: [Page: [Route]] = [:]
    /// On top of the page that is open.
    var path: [Route] {
        get { paths[page] ?? [] }
        set { paths[page] = newValue }
    }

    /// The receipts, and on top of them this.
    func show(_ routes: [Route]) {
        page = .receipts
        path = routes
    }
}

struct RootView: View {
    @Environment(Store.self) private var store
    @State private var navigator = Navigator()
    @State private var capture = Capture()

    var body: some View {
        TabView(selection: $navigator.page) {
            Tab(value: .receipts) { stack(.receipts) { OverviewScreen() } } label: { Glyph.receipt.image.accessibilityLabel("Belege") }
            Tab(value: .entry) { stack(.entry) { EntryPage(job: .new).tint(.onAction) } } label: { Glyph.plus.image.accessibilityLabel("Eintragen") }
            Tab(value: .settings) { stack(.settings) { SettingsScreen() } } label: { Glyph.gear.image.accessibilityLabel("Einstellungen") }
        }
        // the one colour is for what is to be done, not for the bars
        .tint(navigator.page == .entry ? .onAction : .ink)
        .modifier(CaptureHost(capture: capture))
        .environment(navigator)
        .environment(capture)
        // above the bar
        .overlay(alignment: .bottom) { ToastView().padding(.bottom, Metrics.control + 16) }
        .onChange(of: QuickStart.shared.wanted, initial: true) { _, wanted in
            guard let wanted else { return }
            QuickStart.shared.wanted = nil
            (navigator.page, navigator.paths[.entry]) = (.entry, [])
            capture.start(wanted == .scan ? .photo : .dictation)
        }
        .onAppear {
            Questions.shared.open = { [navigator] in navigator.show([$0]) }
            capture.dictation.transcribe = { [core = store.core] in try await core.transcribe(wav: $0) }
            openForScreenshot()
        }
    }

    private func stack(_ page: Navigator.Page, @ViewBuilder root: () -> some View) -> some View {
        NavigationStack(path: Binding { navigator.paths[page] ?? [] } set: { navigator.paths[page] = $0 }) {
            root()
                .navigationDestination(for: Route.self) { route in
                    Group {
                        switch route {
                        case .receipt(let id): ReceiptScreen(id: id).id(id)
                        case .trips: TripsScreen()
                        case .trip(let id): TripScreen(id: id)
                        case .licences: LicencesScreen()
                        }
                    }
                    .tint(.ink)
                    .toolbarVisibility(.hidden, for: .tabBar)
                }
        }
        .tint(page == .entry ? .onAction : .ink)
    }

    /// Launch argument for screenshots: `-open tankstelle` opens the first receipt a search finds.
    private func openForScreenshot() {
        #if DEBUG
        if let kind = UserDefaults.standard.string(forKey: "capture") {
            let receipt = UserDefaults.standard.string(forKey: "open").flatMap { store.overview(.all(search: $0)).months.first?.rows.first?.id }
            capture.start(["file": .file, "dictation": .dictation][kind] ?? .photo, for: receipt)
        }
        switch UserDefaults.standard.string(forKey: "page") {
        case "receipts": navigator.page = .receipts
        case "trips": navigator.path = [.trips]
        case "trip": navigator.path = [.trips, .trip(store.trips[0].id)]
        case "settings": navigator.page = .settings
        case "licences": (navigator.page, navigator.paths) = (.settings, [.settings: [.licences]])
        default: break
        }
        guard let wanted = UserDefaults.standard.string(forKey: "open"), navigator.path.isEmpty else { return }
        let found = store.overview(.all(search: wanted)).months.first?.rows.first
        if let found { navigator.show([.receipt(found.id)]) }
        #endif
    }
}

extension Query {
    static func all(search: String = "") -> Query {
        Query(search: search, status: nil, category: nil, trip: nil, project: nil, from: nil, until: nil, attention: false)
    }
}
