import GroschenCore
import SwiftUI

/// The server this iPhone belongs to, the other devices, the key for the day all of them are lost, and the ways out.
struct DevicesScreen: View {
    @Environment(Store.self) private var store

    var body: some View {
        if store.home.alone, !store.home.demo { Alone() } else { Connected() }
    }
}

private struct Alone: View {
    @Environment(Store.self) private var store

    var body: some View {
        let unsent = store.unsent
        FullPage {
            VStack(alignment: .leading, spacing: 8) {
                Spacer()
                Text("Dieses iPhone ist für sich allein").font(.figure(.title))
                Text("Mit einem Server kommen deine Belege zur Prüfung und auf deine anderen Geräte.").foregroundStyle(.muted)
                if unsent > 0 { Text(unsent == 1 ? "Was du schon eingetragen hast, kommt mit." : "Die \(unsent) Einträge von hier kommen mit.").foregroundStyle(.muted) }
                Spacer()
                Spacer()
                CodeButtons()
                Text("Den Code zeigt dein Admin oder ein gekoppeltes Gerät. Dein Wiederherstellungsschlüssel geht auch.")
                    .font(.text(.subheadline))
                    .foregroundStyle(.muted)
                    .padding(.top, 8)
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.bottom, 12)
        }
        .background(Color.paper)
        .navigationTitle("Geräte")
        .navigationBarTitleDisplayMode(.inline)
    }
}

private struct Connected: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @State private var devices: [DeviceInfo]?
    @State private var account: AccountInfo?
    @State private var isDirect: Bool?
    @State private var problem: String?
    @State private var connects = false
    @State private var removing: DeviceInfo?
    @State private var leaves = false
    @State private var deletes = false
    @State private var isDeleting = false

    var body: some View {
        let home = store.home, isWaiting = home.standing == .waiting
        SettingsPage(title: "Geräte") {
            VStack(alignment: .leading, spacing: 0) {
                ValueRow(label: "Stand", text: home.connection, isNeeded: isWaiting, action: nil)
                if isWaiting {
                    ValueRow(label: "Nummer", text: home.checkNumber, action: nil)
                    Note(text: "Dein Admin sieht dieselbe Nummer und muss dich noch freigeben. Bis dahin sammelst du hier schon Belege.")
                }
                if let synced = home.synced { ValueRow(label: "Zuletzt abgeglichen", text: ago(synced), action: nil) }
                if home.unsent > 0 { ValueRow(label: "Noch zu senden", text: "\(home.unsent)", action: nil) }
                if let isDirect { ValueRow(label: "Verbindung", text: isDirect ? "Direkt" : "Über ein Relay", action: nil) }
                if !home.name.isEmpty { ValueRow(label: "Name", text: home.name, action: nil) }
                if !home.company.isEmpty { ValueRow(label: "Firma", text: home.company, action: nil) }
            }
            if !isWaiting {
                SectionHead(text: "Geräte")
                if devices == nil, problem == nil { TurningCoin().padding(.horizontal, Metrics.margin - Metrics.edge).padding(.vertical, 14) }
                ForEach(devices ?? [], id: \.id) { device in DeviceRow(device: device) { removing = device } }
                if let problem { Note(text: problem) }
                Panel { ActionRow(title: "Gerät hinzufügen", glyph: .plus) { connects = true } }.padding(.top, 8)
                if let account { KeyRows(account: account) { await load() } }
            }
            Panel {
                ActionRow(title: "Dieses iPhone trennen", glyph: .leave, isDangerous: true) { leaves = true }
                if !isWaiting {
                    ActionRow(title: "Alles auf dem Server löschen", glyph: .trash, isDangerous: true) { deletes = true }
                        .disabled(isDeleting)
                        .opacity(isDeleting ? 0.5 : 1)
                }
            }
            .padding(.top, 28)
        }
        .task(id: "\(connects) \(home.online) \(isWaiting)") { await load() }
        .refreshable {
            await store.sync()
            await load()
        }
        .sheet(isPresented: $connects) { NewDeviceSheet() }
        .modifier(LeaveDialog(isPresented: $leaves))
        .alert("„\(removing?.name ?? "")“ entfernen?", isPresented: Binding { removing != nil } set: { if !$0 { removing = nil } }, presenting: removing) { device in
            Button("Entfernen", role: .destructive) { remove(device) }
            Button("Abbrechen", role: .cancel) {}
        } message: { _ in
            Text("Es bekommt nichts mehr vom Server. Was es noch nicht gesendet hat, fehlt dir.")
        }
        .alert("Alles auf dem Server löschen?", isPresented: $deletes) {
            Button("Löschen", role: .destructive, action: deleteAll)
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text("Deine Belege und Reisen verschwinden, und alle deine Geräte werden getrennt. Was schon geprüft ist, muss die Firma aufbewahren und bleibt dort. Das lässt sich nicht rückgängig machen.")
        }
        .onAppear {
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "new") { connects = true }
            #endif
        }
    }

    private func ago(_ seconds: Int64) -> String {
        let date = Date(timeIntervalSince1970: Double(seconds))
        return date.timeIntervalSinceNow > -60 ? "Gerade eben" : date.formatted(.relative(presentation: .named).locale(Locale(identifier: "de_DE")))
    }

    private func load() async {
        guard store.home.standing == .ready || store.home.demo else { return }
        isDirect = await store.core.isDirect()
        do {
            devices = try await store.core.devices()
            problem = nil
            account = try await store.core.account()
        } catch {
            problem = message(of: error)
        }
    }

    private func remove(_ device: DeviceInfo) {
        Task {
            do { try await store.core.removeDevice(id: device.id) } catch { store.failure = message(of: error) }
            await load()
        }
    }

    private func deleteAll() {
        guard !store.home.demo else { return session.endPreview() }
        isDeleting = true
        Task {
            await store.deleteAll()
            isDeleting = false
        }
    }
}

private struct DeviceRow: View {
    let device: DeviceInfo
    let remove: () -> Void
    /// Room for the wider of the two symbols.
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        HStack(spacing: 12) {
            (device.isPhone ? Glyph.phoneDevice : .desktop).image.frame(width: column).foregroundStyle(.secondary).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(device.name).fontWeight(.semibold)
                Text(device.this ? "Dieses Gerät" : "Zuletzt \(formatDay(seconds: device.seen))").font(.text(.subheadline)).foregroundStyle(.secondary)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            if !device.this {
                Button("„\(device.name)“ entfernen", glyph: .trash) { remove() }
                    .labelStyle(.iconOnly)
                    .roundKey()
                    .buttonStyle(.pressed)
                    .frame(width: 44, height: 44, alignment: .trailing)
                    .contentShape(.rect)
                    .padding(.vertical, -6)
            }
        }
        .padding(.vertical, 9)
        .padding(.horizontal, Metrics.margin - Metrics.edge)
    }
}

/// The key that brings the receipts back when no device is left.
private struct KeyRows: View {
    @Environment(Store.self) private var store
    let account: AccountInfo
    let changed: () async -> Void
    @State private var shown: ShownKey?
    @State private var renews = false
    @State private var isBusy = false

    private struct ShownKey: Identifiable {
        let text: String
        var id: String { text }
    }

    var body: some View {
        let here = store.core.recoveryKey()
        SectionHead(text: "Wiederherstellungsschlüssel")
        Note(text: account.recovery == nil ? "Verlierst du alle Geräte, kommst du nur mit ihm wieder an deine Belege." : "Erstellt am \(formatDay(seconds: account.recovery ?? 0))\(here == nil ? " auf einem anderen Gerät" : "")")
        Panel {
            if account.recovery == nil {
                ActionRow(title: "Schlüssel erstellen", glyph: .key, action: make).disabled(isBusy)
            } else {
                if let here { ActionRow(title: "Schlüssel zeigen", glyph: .key) { shown = ShownKey(text: here) } }
                ActionRow(title: "Schlüssel erneuern", glyph: .again) { renews = true }.disabled(isBusy)
            }
        }
        .padding(.top, 4)
        // belongs to one view of the group
        Color.clear.frame(height: 0)
            .sheet(item: $shown) { KeySheet(text: $0.text) }
            .alert("Schlüssel erneuern?", isPresented: $renews) {
                Button("Erneuern", action: make)
                Button("Abbrechen", role: .cancel) {}
            } message: {
                Text("Der bisherige Schlüssel gilt dann nicht mehr.")
            }
    }

    private func make() {
        isBusy = true
        Task {
            do {
                shown = ShownKey(text: try await store.core.newRecoveryKey())
                await changed()
            } catch {
                store.failure = message(of: error)
            }
            isBusy = false
        }
    }
}

private struct KeySheet: View {
    @Environment(\.dismiss) private var dismiss
    let text: String

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text("Bewahre ihn auf wie ein Passwort, nicht nur auf diesem iPhone. Auf einem neuen Gerät fügst du ihn statt eines Codes ein.")
                        .foregroundStyle(.muted)
                    Text(verbatim: text)
                        .font(.system(.body, design: .monospaced, weight: .medium))
                        .lineSpacing(6)
                        .textSelection(.enabled)
                        .padding(18)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(Color.tile, in: .rect(cornerRadius: Metrics.key, style: .continuous))
                        .privacySensitive()
                        .accessibilityLabel("Wiederherstellungsschlüssel")
                    ShareLink(item: text) { Text("Sichern") }.buttonStyle(.big)
                }
                .padding(.horizontal, Metrics.margin)
                .padding(.vertical, 8)
            }
            .navigationTitle("Wiederherstellungsschlüssel")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", glyph: .close, role: .cancel) { dismiss() } }
            }
        }
        .foregroundStyle(.ink)
        .calmSheet([.medium, .large])
    }
}

/// A code for one more device, new as soon as it has run out.
private struct NewDeviceSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @State private var code: PairingCode?
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            FullPage {
                VStack(spacing: 22) {
                    if let code, let picture = QRCode.picture(code.link) {
                        Image(uiImage: picture)
                            .interpolation(.none)
                            .resizable()
                            .scaledToFit()
                            .frame(maxWidth: 240)
                            .padding(18)
                            .background(.white, in: .rect(cornerRadius: Metrics.key))
                            .accessibilityLabel("QR-Code zum Verbinden")
                        Text("Mit Groschen auf dem anderen Gerät scannen.").foregroundStyle(.secondary).multilineTextAlignment(.center)
                        ShareLink(item: code.text) { Text("Code teilen").frame(minWidth: 44, minHeight: 44).contentShape(.rect) }.fontWeight(.medium)
                    } else if let problem {
                        Text(problem).foregroundStyle(.secondary).multilineTextAlignment(.center)
                    } else {
                        TurningCoin(size: 48)
                    }
                }
                .padding(Metrics.margin)
            }
            .navigationTitle("Gerät hinzufügen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", glyph: .close, role: .cancel) { dismiss() } }
            }
        }
        .calmSheet([.medium, .large])
        .task {
            while !Task.isCancelled {
                do {
                    let new = try await store.core.newCode()
                    (code, problem) = (new, nil)
                    try? await Task.sleep(for: .seconds(max(30, Double(new.seconds) - 20)))
                } catch {
                    (code, problem) = (nil, message(of: error))
                    try? await Task.sleep(for: .seconds(5))
                }
            }
        }
    }
}
