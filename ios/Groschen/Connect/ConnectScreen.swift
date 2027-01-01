import GroschenCore
import SwiftUI

/// The first page of a new app: with a code from the company or from another device.
struct ConnectScreen: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @State private var scans = false
    @State private var found: FoundCode?
    @State private var unsent = 0
    @State private var pretends = false
    @Environment(\.scenePhase) private var phase

    var body: some View {
        FullPage {
            VStack(alignment: .leading, spacing: 0) {
                Spacer()
                Text("Groschen").font(.figure(40))
                Text("Zum Verbinden brauchst du den Code deiner Firma oder den von einem deiner anderen Geräte.")
                    .foregroundStyle(.secondary)
                    .padding(.top, 8)
                // an admin has removed this iPhone before everything was sent, or something was shared before there was a server
                if unsent > 0 {
                    Text("Noch nicht gesendet: \(entries(unsent)).\(store.home.unsent == 0 ? "" : " Verbinde dich wieder mit demselben Server, dann \(unsent == 1 ? "kommt er" : "kommen sie") an.")")
                        .foregroundStyle(.actionText)
                        .padding(.top, 16)
                }
                Spacer()
                Spacer()
                VStack(spacing: 12) {
                    WideButton(title: "Code scannen", isMain: true) { scans = true }
                    WideButton(title: "Code einfügen") { take(UIPasteboard.general.string ?? "") }
                    Button { session.startPreview() } label: {
                        Text("Ansehen ohne Server").fontWeight(.medium).padding(.horizontal, 16).frame(minHeight: 48).contentShape(.rect)
                    }
                }
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.bottom, 8)
        }
        .fullScreenCover(isPresented: $scans) {
            CodeScanScreen { text in
                scans = false
                take(text)
            }
        }
        // something may have been shared in the meantime
        .onChange(of: phase, initial: true) { unsent = store.unsent }
        .onChange(of: store.revision) { unsent = store.unsent }
        .sheet(item: $found) { JoinSheet(code: $0) }
        .onChange(of: session.link, initial: true) { _, link in
            guard let link else { return }
            session.link = nil
            take(link)
        }
        .onAppear {
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "otherServer"), pretends == false { pretendOtherServer() }
            if let text = UserDefaults.standard.string(forKey: "clipboard") { UIPasteboard.general.string = text }
            if let code = UserDefaults.standard.string(forKey: "code") { take(code) }
            if UserDefaults.standard.bool(forKey: "scan") { scans = true }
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
        (pretends, unsent) = (true, store.unsent)
        Task { UIPasteboard.general.string = try? await Store.demo().core.newCode().text }
    }
    #endif

    private func take(_ text: String) {
        if let info = store.core.lookAtCode(text: text) {
            let isOther = info.otherServer || pretends
            found = FoundCode(text: text, isCompany: info.company, isOtherServer: isOther, lost: isOther ? store.unsent : 0)
        } else {
            store.failure = text.isBlank ? "In der Zwischenablage ist kein Code." : "Das ist kein Code von Groschen, oder er ist unvollständig."
        }
    }
}

/// Receipts and trips.
private func entries(_ n: Int) -> String { n == 1 ? "1 Eintrag" : "\(n) Einträge" }

struct FoundCode: Identifiable {
    let text: String
    /// Asks for the name; the code of an own device knows it.
    let isCompany: Bool
    /// What was made for another server and would be deleted.
    let isOtherServer: Bool
    let lost: Int
    var id: String { text }
}

struct WideButton: View {
    let title: String
    var isMain = false
    var isBusy = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                Text(title).opacity(isBusy ? 0 : 1)
                if isBusy { ProgressView().tint(isMain ? .onAction : nil) }
            }
        }
        .buttonStyle(BigButton(look: isMain ? .main : .beside))
        .disabled(isBusy)
    }
}

/// Never joins by itself: a link could come from anywhere.
private struct JoinSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    let code: FoundCode
    @AppStorage("name") private var name = ""
    @State private var isBusy = false
    @State private var asks = false
    @State private var problem: String?
    @FocusState private var isNaming: Bool

    var body: some View {
        NavigationStack {
            FullPage {
                VStack(alignment: .leading, spacing: 0) {
                    if code.isCompany {
                        TextField("Vor- und Nachname", text: $name)
                            .font(.text(.title3, .medium))
                            .textContentType(.name)
                            .submitLabel(.join)
                            .focused($isNaming)
                            .onSubmit(begin)
                            .padding(16)
                            .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                    } else {
                        Text("Danach siehst du hier deine Ausgaben.")
                            .foregroundStyle(.secondary)
                            .padding(.top, 8)
                    }
                    if let problem {
                        Text(problem).font(.text(.subheadline)).foregroundStyle(.actionText).padding(.top, 12)
                    }
                    Spacer(minLength: 16)
                    WideButton(title: "Verbinden", isMain: true, isBusy: isBusy, action: begin)
                        .disabled(code.isCompany && name.isBlank)
                }
                .padding(.horizontal, Metrics.margin)
                .padding(.bottom, 12)
            }
            .navigationTitle(code.isCompany ? "Wie heißt du?" : "Dieses iPhone verbinden")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", glyph: .close, role: .cancel) { dismiss() } }
            }
        }
        .calmSheet([.height(270), .large])
        .interactiveDismissDisabled(isBusy)
        .alert("Anderer Server", isPresented: $asks) {
            Button("Löschen und verbinden", role: .destructive, action: join)
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Noch nicht gesendet: \(entries(code.lost)). Beim Verbinden mit einem anderen Server \(code.lost == 1 ? "wird er" : "werden sie") gelöscht.")
        }
        .onAppear {
            isNaming = code.isCompany
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "joins") { UserDefaults.standard.bool(forKey: "deletes") ? join() : begin() }
            #endif
        }
    }

    private func begin() {
        guard !isBusy, !(code.isCompany && name.isBlank) else { return }
        if code.lost > 0 { asks = true } else { join() }
    }

    private func join() {
        (isBusy, problem) = (true, nil)
        Task {
            do {
                try await store.join(code.text, name: name.trimmingCharacters(in: .whitespaces), isOtherServer: code.isOtherServer)
                dismiss()
            } catch {
                problem = message(of: error)
            }
            isBusy = false
        }
    }
}

/// An admin has to let the person in; the page goes on by itself.
struct WaitingScreen: View {
    @Environment(Store.self) private var store
    let isBlocked: Bool
    @State private var asks = false

    var body: some View {
        FullPage {
            VStack(alignment: .leading, spacing: 8) {
                Spacer()
                Text(isBlocked ? "Kein Zugang" : "Gleich geht es los").font(.figure(.title))
                Text(isBlocked ? "Dein Zugang ist gesperrt. Frag deinen Admin." : "Dein Admin muss dich noch freigeben. Danach geht es hier von selbst weiter.")
                    .foregroundStyle(.secondary)
                if !isBlocked {
                    if !store.home.checkNumber.isEmpty {
                        VStack(alignment: .leading, spacing: 0) {
                            Text(store.home.checkNumber).font(.figure(40)).monospacedDigit()
                            Text("An dieser Nummer erkennt der Admin dein iPhone.").foregroundStyle(.secondary)
                        }
                        .padding(.top, 20)
                        .accessibilityElement(children: .combine)
                    }
                    HStack(spacing: 10) {
                        if store.home.online { ProgressView() }
                        Text(store.home.online ? "Wartet auf Freigabe" : "Keine Verbindung").foregroundStyle(store.home.online ? AnyShapeStyle(.secondary) : AnyShapeStyle(.action))
                    }
                    .font(.text(.subheadline))
                    .padding(.top, 14)
                }
                Spacer()
                Spacer()
                WideButton(title: "Verbindung trennen") { asks = true }
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.bottom, 8)
        }
        .modifier(LeaveDialog(isPresented: $asks))
    }
}

/// Everything on this device goes; what was sent stays at the server.
struct LeaveDialog: ViewModifier {
    @Environment(Store.self) private var store
    @Binding var isPresented: Bool

    private var consequence: String {
        switch store.unsent {
        case 0: "Die Belege auf diesem iPhone werden gelöscht. Auf dem Server bleiben sie."
        case 1: "Die Belege auf diesem iPhone werden gelöscht, auch 1 Änderung, die noch nicht gesendet ist."
        default: "Die Belege auf diesem iPhone werden gelöscht, auch \(store.unsent) Änderungen, die noch nicht gesendet sind."
        }
    }

    func body(content: Content) -> some View {
        content.alert("Verbindung trennen?", isPresented: $isPresented) {
            Button("Trennen", role: .destructive) { Task { await store.leave() } }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text(consequence)
        }
    }
}
