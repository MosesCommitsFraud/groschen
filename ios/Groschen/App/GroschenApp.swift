import SwiftUI
import UserNotifications

@main
struct GroschenApp: App {
    @State private var session: Session

    init() {
        let session = Session()
        _session = State(initialValue: session)
        Background.register(session)
        UNUserNotificationCenter.current().delegate = Questions.shared
        // the bars are not SwiftUI's
        if let font = UIFont(name: Font.face(.semibold), size: 17) { UINavigationBar.appearance().titleTextAttributes = [.font: font] }
    }

    var body: some Scene {
        WindowGroup {
            StartView()
                .environment(session)
                .font(.text(.body))
                .onOpenURL { if $0.scheme == "groschen" { session.link = $0.absoluteString } }
        }
    }
}

/// The own receipts, or the preview in their place.
@Observable
final class Session {
    private(set) var store: Result<Store, any Error>
    /// A "groschen:" link that was opened and is still to be looked at.
    var link: String?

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
            StandingView()
                .overlay { ShareCardForScreenshot() }
                .modifier(Connected(store: store))
                .modifier(LockCover())
                .environment(store)
                .calmMotion()
                .id(ObjectIdentifier(store))
        case .failure(let error):
            // never start empty over receipts that could not be read
            NothingHere(text: "Die Belege lassen sich nicht öffnen", glyph: .warning, detail: message(of: error))
        }
    }
}

/// Where this iPhone stands with the company's server.
private struct StandingView: View {
    @Environment(Store.self) private var store

    var body: some View {
        switch store.home.demo ? .ready : store.home.standing {
        case .new: ConnectScreen()
        case .waiting: WaitingScreen(isBlocked: false)
        case .blocked: WaitingScreen(isBlocked: true)
        case .ready: RootView()
        }
    }
}

/// Tells the core about the world around it, and the person what went wrong.
private struct Connected: ViewModifier {
    @Environment(\.scenePhase) private var phase
    @Environment(Session.self) private var session
    let store: Store

    func body(content: Content) -> some View {
        content
            .onChange(of: store.failure) { _, text in
                guard let text else { return }
                store.failure = nil
                Task { await Failure.show(text) }
            }
            .onChange(of: phase, initial: true) { _, now in
                store.core.setActive(active: now != .background)
                switch now {
                // inactive: open, but under a question of the system
                case .active, .inactive: store.takeIn()
                case .background: Background.begin(store)
                default: break
                }
            }
            .onChange(of: session.link) { _, link in
                // the connect page takes it itself
                guard link != nil, store.home.demo || store.home.standing != .new else { return }
                session.link = nil
                store.failure = store.home.demo ? "Beende zuerst die Vorschau in den Einstellungen." : "Dieses iPhone ist schon verbunden."
            }
            .task {
                for await _ in Network.changes() { store.core.networkChanged() }
            }
    }
}

/// Launch arguments `-share YES` and `-widget YES`: the card of the share extension and the widget, which have no window of
/// their own to take a picture of.
private struct ShareCardForScreenshot: View {
    @State private var items: SharedItems?

    var body: some View {
        #if DEBUG
        if UserDefaults.standard.bool(forKey: "widget") {
            VStack(spacing: 24) {
                ForEach([Snapshot(open: "508,50 €"), Snapshot(open: "1.508,50 €", questions: 2), Snapshot()], id: \.open) { snapshot in
                    OpenSum(snapshot: snapshot).padding(16).frame(width: 170, height: 170).background(Color.paper, in: .rect(cornerRadius: 28))
                }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(Color(uiColor: .systemGray3))
        }
        if UserDefaults.standard.bool(forKey: "share") {
            ShareCard(content: items.map { .ready($0) } ?? .loading) { _ in } cancel: {}
                .task {
                    let provider = NSItemProvider(contentsOf: StagedCamera.folder.appending(path: "tankstelle.jpg"))
                    items = try? await SharedItems.collect([provider].compactMap(\.self), into: Inbox(folder: .temporaryDirectory))
                }
        }
        #endif
    }
}
