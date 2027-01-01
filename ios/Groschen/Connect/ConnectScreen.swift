import GroschenCore
import SwiftUI

/// An admin has removed this iPhone, or another device of the same person has.
struct RemovedScreen: View {
    @Environment(Store.self) private var store
    @Environment(\.scenePhase) private var phase
    @State private var unsent = 0
    @State private var leaves = false

    var body: some View {
        FullPage {
            VStack(alignment: .leading, spacing: 0) {
                Spacer()
                Text("Nicht mehr verbunden").font(.figure(.title))
                Text("Dieses iPhone wurde vom Server entfernt. Mit einem neuen Code verbindest du es wieder.")
                    .foregroundStyle(.secondary)
                    .padding(.top, 8)
                if unsent > 0 {
                    Text("Noch nicht gesendet: \(entries(unsent)). Mit demselben Server \(unsent == 1 ? "kommt er" : "kommen sie") noch an.")
                        .foregroundStyle(.actionText)
                        .padding(.top, 16)
                }
                Spacer()
                Spacer()
                CodeButtons()
                Button { leaves = true } label: {
                    Text("Ohne Server neu beginnen").fontWeight(.medium).frame(maxWidth: .infinity, minHeight: 48).contentShape(.rect)
                }
                .padding(.top, 12)
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.bottom, 8)
        }
        .background(Color.paper)
        // something may have been shared in the meantime
        .onChange(of: phase, initial: true) { unsent = store.unsent }
        .onChange(of: store.revision) { unsent = store.unsent }
        .modifier(LeaveDialog(isPresented: $leaves))
    }
}

/// Receipts and trips.
private func entries(_ n: Int) -> String { n == 1 ? "1 Eintrag" : "\(n) Einträge" }

struct WideButton: View {
    let title: String
    var isMain = false
    var isBusy = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ZStack {
                Text(title).opacity(isBusy ? 0 : 1)
                if isBusy { TurningCoin(size: 24, ink: isMain ? .onAction : .ink) }
            }
        }
        .buttonStyle(BigButton(look: isMain ? .main : .beside))
        .disabled(isBusy)
    }
}

/// Never joins by itself: a link could come from anywhere.
struct JoinSheet: View {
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
                        Text("Danach siehst du hier dieselben Ausgaben wie auf deinen anderen Geräten.")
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

/// An admin has locked the person out.
struct BlockedScreen: View {
    @State private var leaves = false

    var body: some View {
        FullPage {
            VStack(alignment: .leading, spacing: 8) {
                Spacer()
                Text("Kein Zugang").font(.figure(.title))
                Text("Dein Zugang ist gesperrt. Frag deinen Admin.").foregroundStyle(.secondary)
                Spacer()
                Spacer()
                WideButton(title: "iPhone trennen") { leaves = true }
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.bottom, 8)
        }
        .background(Color.paper)
        .modifier(LeaveDialog(isPresented: $leaves))
    }
}

/// Everything on this device goes; what was sent stays at the server.
struct LeaveDialog: ViewModifier {
    @Environment(Store.self) private var store
    @Environment(Session.self) private var session
    @Binding var isPresented: Bool

    private var consequence: String {
        switch store.unsent {
        case 0: "Die Belege auf diesem iPhone werden gelöscht. Auf dem Server bleiben sie. Ist es dein einziges Gerät, kommst du nur mit dem Wiederherstellungsschlüssel wieder an sie."
        case 1: "Die Belege auf diesem iPhone werden gelöscht, auch 1 Änderung, die noch nicht gesendet ist."
        default: "Die Belege auf diesem iPhone werden gelöscht, auch \(store.unsent) Änderungen, die noch nicht gesendet sind."
        }
    }

    func body(content: Content) -> some View {
        content.alert("iPhone trennen?", isPresented: $isPresented) {
            Button("Trennen", role: .destructive) { if store.home.demo { session.endPreview() } else { Task { await store.leave() } } }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text(consequence)
        }
    }
}
