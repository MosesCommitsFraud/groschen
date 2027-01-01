import GroschenCore
import SwiftUI

/// The way to a server: a code is scanned, pasted or comes with a link, and a sheet asks before anything happens.
@Observable
final class Pairing {
    var scans = false
    fileprivate(set) var found: FoundCode?
    /// For tests, see `pretendOtherServer`.
    fileprivate var pretends = false

    func take(_ text: String, _ store: Store) {
        guard store.home.alone || store.home.standing == .new, !store.home.demo else {
            store.failure = store.home.demo ? "Schalte zuerst die Vorschau in den Einstellungen aus." : "Dieses iPhone ist schon verbunden."
            return
        }
        if let info = store.core.lookAtCode(text: text) {
            let isOther = info.otherServer || pretends
            found = FoundCode(text: text, isCompany: info.company, isOtherServer: isOther, lost: isOther ? store.unsent : 0)
        } else {
            store.failure = text.isBlank ? "In der Zwischenablage ist kein Code." : "Das ist kein Code von Groschen, oder er ist unvollständig."
        }
    }
}

struct FoundCode: Identifiable {
    let text: String
    /// Asks for the name; the code of an own device knows it.
    let isCompany: Bool
    /// What was made for another server and would be deleted.
    let isOtherServer: Bool
    let lost: Int
    var id: String { text }
}

/// Lies over every page: a link may be opened wherever the app is.
struct PairingHost: ViewModifier {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @State private var pairing = Pairing()

    func body(content: Content) -> some View {
        content
            .environment(pairing)
            .fullScreenCover(isPresented: $pairing.scans) {
                CodeScanScreen { text in
                    pairing.scans = false
                    pairing.take(text, store)
                }
            }
            .sheet(item: $pairing.found) { JoinSheet(code: $0) }
            .onChange(of: session.link, initial: true) { _, link in
                guard let link else { return }
                session.link = nil
                pairing.take(link, store)
            }
            .onAppear {
                #if DEBUG
                if Launch.isRemoved, !store.home.demo, !pairing.pretends { pretendOtherServer() }
                if let text = UserDefaults.standard.string(forKey: "clipboard") { UIPasteboard.general.string = text }
                if let code = UserDefaults.standard.string(forKey: "code") { pairing.take(code, store) }
                #endif
            }
    }

    #if DEBUG
    /// Launch argument `-otherServer YES`: two things wait for a server that this iPhone no longer has, and the code of
    /// another one is ready to be pasted.
    private func pretendOtherServer() {
        for old in store.inbox.waiting() { store.inbox.remove(old.folder) }
        for text in ["Taxi zum Bahnhof", "Parkuhr"] {
            guard let place = try? store.inbox.prepare() else { continue }
            try? store.inbox.hand(in: place, InboxEntry(id: store.core.newId(), created: Int64(Date.now.timeIntervalSince1970), spoken: text))
        }
        pairing.pretends = true
        Task { UIPasteboard.general.string = try? await Store.demo().core.newCode().text }
    }
    #endif
}

/// Both ways to hand in a code.
struct CodeButtons: View {
    @Environment(Store.self) private var store
    @Environment(Pairing.self) private var pairing

    var body: some View {
        VStack(spacing: 12) {
            WideButton(title: "Code scannen", isMain: true) { pairing.scans = true }
            WideButton(title: "Code einfügen") { pairing.take(UIPasteboard.general.string ?? "", store) }
        }
    }
}
