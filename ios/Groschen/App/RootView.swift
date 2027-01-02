import GroschenCore
import SwiftUI

enum Route: Hashable {
    case receipt(String)
    case trip(String)
    /// What was spent on a category in the month of this day.
    case spent(month: String, category: String)
    case devices, ai, storage, categories, about, licences
}

/// Which of the five pages is open, and what lies on top of each.
@Observable
final class Navigator {
    enum Page { case receipts, calendar, entry, trips, settings }

    var page: Page
    var paths: [Page: [Route]] = [:]
    /// On top of the page that is open.
    var path: [Route] {
        get { paths[page] ?? [] }
        set { paths[page] = newValue }
    }

    init(first: Page) { page = first }

    /// On top of the page it belongs to.
    func open(_ route: Route) {
        page = switch route {
        case .receipt: .receipts
        case .trip: .trips
        case .spent: .calendar
        default: .settings
        }
        path = [route]
    }

    /// The receipts, and on top of them this.
    func show(_ routes: [Route]) {
        page = .receipts
        path = routes
    }
}

struct RootView: View {
    @Environment(Store.self) private var store
    @State private var navigator: Navigator
    @State private var capture = Capture()

    init(first: Navigator.Page) { _navigator = State(initialValue: Navigator(first: first)) }

    var body: some View {
        TabView(selection: $navigator.page) {
            Tab(value: .receipts) { stack(.receipts) { OverviewScreen() } } label: { Glyph.receipt.image.accessibilityLabel("Belege") }
            Tab(value: .calendar) { stack(.calendar) { CalendarScreen() } } label: { Glyph.calendar.image.accessibilityLabel("Kalender") }
            // what one comes for is always in the middle
            Tab(value: .entry) { stack(.entry) { EntryPage(job: .new).tint(.onAction) } } label: { Glyph.plus.image.accessibilityLabel("Eintragen") }
            Tab(value: .trips) { stack(.trips) { TripsScreen() } } label: { Glyph.suitcase.image.accessibilityLabel("Reisen") }
                // how many of them an admin has a question about
                .badge(store.trips.count { $0.status == .question })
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
            Questions.shared.open = { [navigator] in navigator.open($0) }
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
                        case .trip(let id): TripScreen(id: id)
                        case .spent(let month, let category): SpentScreen(month: month, category: category)
                        case .devices: DevicesScreen()
                        case .ai: AIScreen()
                        case .storage: StorageScreen()
                        case .categories: CategoriesScreen()
                        case .about: AboutScreen()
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
        case "calendar": navigator.page = .calendar
        case "trips": navigator.page = .trips
        case "trip": navigator.open(.trip(store.trips[0].id))
        case "settings": navigator.page = .settings
        case "devices": navigator.open(.devices)
        case "ai": navigator.open(.ai)
        case "storage": navigator.open(.storage)
        case "categories": navigator.open(.categories)
        case "about": navigator.open(.about)
        case "licences": navigator.open(.licences)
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
