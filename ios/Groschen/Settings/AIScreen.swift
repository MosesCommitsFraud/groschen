import GroschenCore
import SwiftUI

/// Whether the server's AI reads one's own receipts; for admins also which model does.
struct AIScreen: View {
    @Environment(Store.self) private var store
    @State private var ai: AiInfo?
    @State private var problem: String?
    @State private var isBusy = false
    @State private var picks = false

    private var isAlone: Bool { store.home.alone && !store.home.demo }

    private var title: String {
        if isAlone { return "Die KI gehört zum Server" }
        guard let ai else { return problem == nil ? "Wird geprüft" : "Keine Verbindung" }
        return !ai.there ? "Der Server hat keine KI" : !ai.on ? "Ausgeschaltet" : ai.problem.isEmpty ? "Liest deine Belege" : "Antwortet nicht"
    }

    private var detail: String {
        if isAlone { return "Sobald dieses iPhone gekoppelt ist, liest sie deine Belege." }
        guard let ai else { return problem ?? "" }
        if !ai.there { return store.home.admin ? "Adresse und Schlüssel trägst du am Server ein." : "Dein Admin kann eine einrichten." }
        return ai.on ? ai.problem : "Betrag, Datum und Kategorie trägst du selbst ein."
    }

    var body: some View {
        SettingsPage(title: "KI") {
            VStack(alignment: .leading, spacing: 4) {
                Text(title).font(.figure(.title)).foregroundStyle(.ink)
                if !detail.isEmpty { Text(detail).foregroundStyle(.muted) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
            .padding(.top, 8)
            .padding(.bottom, 18)
            .accessibilityElement(children: .combine)
            if let ai, ai.there {
                Panel {
                    SwitchRow(title: "Meine Belege lesen lassen", isOn: Binding { ai.on } set: { on in change { try await $0.setAi(on: on) } })
                        .disabled(isBusy)
                    if !ai.models.isEmpty { ValueRow(label: "Modell", text: ai.model, prompt: "Auswählen") { picks = true } }
                }
                if ai.models.isEmpty, !ai.model.isEmpty { ValueRow(label: "Modell", text: ai.model, action: nil) }
                Note(text: ai.models.isEmpty ? "Die Bilder gehen an deinen Server, und der fragt die KI." : "Das Modell gilt für alle. Adresse und Schlüssel der KI stehen am Server.")
            }
            if isAlone { Panel { PageRow(title: "Geräte", glyph: .phoneDevice, text: store.home.connection, route: .devices) } }
        }
        .task(id: store.home.online) { await load() }
        .refreshable { await load() }
        .sheet(isPresented: $picks) {
            PickerSheet(title: "Modell", choices: (ai?.models ?? []).map { Choice(id: $0, name: $0, icon: "") }, current: ai?.model ?? "") { model in
                change { try await $0.setModel(model: model) }
                return true
            }
        }
    }

    private func load() async {
        guard !isAlone else { return }
        do {
            ai = try await store.core.ai()
            problem = nil
        } catch {
            (ai, problem) = (nil, message(of: error))
        }
    }

    private func change(_ work: @escaping (Core) async throws -> Void) {
        isBusy = true
        Task {
            do { try await work(store.core) } catch { store.failure = message(of: error) }
            await load()
            isBusy = false
        }
    }
}
