import GroschenCore
import SwiftUI

/// The first page of a new app: with a code from the company or from another device.
struct ConnectScreen: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @State private var scans = false
    @State private var found: FoundCode?

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Spacer()
            Text("Groschen").font(.largeTitle.weight(.semibold))
            Text("Zum Verbinden brauchst du den Code deiner Firma oder den von einem deiner anderen Geräte.")
                .foregroundStyle(.secondary)
                .padding(.top, 8)
            Spacer()
            Spacer()
            VStack(spacing: 12) {
                WideButton(title: "Code scannen", isMain: true) { scans = true }
                WideButton(title: "Code einfügen") { take(UIPasteboard.general.string ?? "") }
                Button("Ansehen ohne Server") { session.startPreview() }
                    .fontWeight(.medium)
                    .frame(minHeight: 48)
            }
        }
        .padding(.horizontal, Metrics.margin)
        .padding(.bottom, 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .fullScreenCover(isPresented: $scans) {
            CodeScanScreen { text in
                scans = false
                take(text)
            }
        }
        .sheet(item: $found) { JoinSheet(code: $0) }
        .onChange(of: session.link, initial: true) { _, link in
            guard let link else { return }
            session.link = nil
            take(link)
        }
        .onAppear {
            #if DEBUG
            if let code = UserDefaults.standard.string(forKey: "code") { take(code) }
            if UserDefaults.standard.bool(forKey: "scan") { scans = true }
            #endif
        }
    }

    private func take(_ text: String) {
        if let info = store.core.lookAtCode(text: text) {
            found = FoundCode(text: text, isCompany: info.company)
        } else {
            store.failure = text.isBlank ? "In der Zwischenablage ist kein Code." : "Das ist kein Code von Groschen, oder er ist unvollständig."
        }
    }
}

struct FoundCode: Identifiable {
    let text: String
    /// Asks for the name; the code of an own device knows it.
    let isCompany: Bool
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
                if isBusy { ProgressView().tint(isMain ? .onAccent : nil) }
            }
            .fontWeight(.semibold)
            .foregroundStyle(isMain ? AnyShapeStyle(.onAccent) : AnyShapeStyle(.primary))
            .frame(maxWidth: .infinity, minHeight: Metrics.control)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .background(isMain ? AnyShapeStyle(.tint) : AnyShapeStyle(Color.fill), in: .capsule)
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
    @State private var problem: String?
    @FocusState private var isNaming: Bool

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 0) {
                if code.isCompany {
                    TextField("Vor- und Nachname", text: $name)
                        .font(.title3.weight(.medium))
                        .textContentType(.name)
                        .submitLabel(.join)
                        .focused($isNaming)
                        .onSubmit(join)
                        .padding(.vertical, 14)
                    Hairline()
                } else {
                    Text("Danach siehst du hier dieselben Ausgaben wie auf deinem anderen Gerät.")
                        .foregroundStyle(.secondary)
                        .padding(.top, 8)
                }
                if let problem {
                    Text(problem).font(.subheadline).foregroundStyle(.attention).padding(.top, 12)
                }
                Spacer(minLength: 16)
                WideButton(title: "Verbinden", isMain: true, isBusy: isBusy, action: join)
                    .disabled(code.isCompany && name.isBlank)
                    .opacity(code.isCompany && name.isBlank ? 0.4 : 1)
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.bottom, 12)
            .navigationTitle(code.isCompany ? "Wie heißt du?" : "Dieses iPhone verbinden")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() } }
            }
        }
        .presentationDetents([.height(270), .large])
        // the green button beneath would shine through the glass
        .presentationBackground(Color(uiColor: .systemBackground))
        .interactiveDismissDisabled(isBusy)
        .onAppear {
            isNaming = code.isCompany
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "joins") { join() }
            #endif
        }
    }

    private func join() {
        guard !isBusy, !(code.isCompany && name.isBlank) else { return }
        (isBusy, problem) = (true, nil)
        Task {
            do {
                try await store.core.join(code: code.text, name: name.trimmingCharacters(in: .whitespaces))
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
        VStack(alignment: .leading, spacing: 8) {
            Spacer()
            Text(isBlocked ? "Kein Zugang" : "Gleich geht es los").font(.largeTitle.weight(.semibold))
            Text(isBlocked ? "Dein Zugang ist gesperrt. Frag deinen Admin." : "Dein Admin muss dich noch freigeben. Danach geht es hier von selbst weiter.")
                .foregroundStyle(.secondary)
            if !isBlocked {
                HStack(spacing: 10) {
                    if store.home.online { ProgressView() }
                    Text(store.home.online ? "Wartet auf Freigabe" : "Keine Verbindung").foregroundStyle(store.home.online ? AnyShapeStyle(.secondary) : AnyShapeStyle(.attention))
                }
                .font(.subheadline)
                .padding(.top, 14)
            }
            Spacer()
            Spacer()
            WideButton(title: "Verbindung trennen") { asks = true }
        }
        .padding(.horizontal, Metrics.margin)
        .padding(.bottom, 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
        .modifier(LeaveDialog(isPresented: $asks))
    }
}

/// Everything on this device goes; what was sent stays at the server.
struct LeaveDialog: ViewModifier {
    @Environment(Store.self) private var store
    @Binding var isPresented: Bool

    private var consequence: String {
        switch store.home.unsent {
        case 0: "Die Belege auf diesem iPhone werden gelöscht. Auf dem Server bleiben sie."
        case 1: "Die Belege auf diesem iPhone werden gelöscht, auch 1 Änderung, die noch nicht gesendet ist."
        default: "Die Belege auf diesem iPhone werden gelöscht, auch \(store.home.unsent) Änderungen, die noch nicht gesendet sind."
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
