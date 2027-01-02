import GroschenCore
import SwiftUI

struct SettingsScreen: View {
    @Environment(Session.self) private var session
    @Environment(Store.self) private var store
    @AppStorage(AppLock.key) private var isLocked = false
    @State private var room: Room?

    var body: some View {
        let home = store.home
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                Panel {
                    PageRow(title: "Geräte", glyph: .phoneDevice, text: home.connection, route: .devices)
                    PageRow(title: "KI", glyph: .reader, text: home.alone ? "" : home.ai ? "An" : "Aus", route: .ai)
                    PageRow(title: "Speicher", glyph: .storage, text: room?.all.size ?? "", route: .storage)
                    PageRow(title: "Kategorien", glyph: .categories, text: "\(store.choices.categories.count)", route: .categories)
                }
                Panel {
                    AppearanceRow()
                    if let name = AppLock.name { SwitchRow(title: "Mit \(name) sperren", glyph: .lock, isOn: $isLocked) }
                    SwitchRow(title: "Vorschau mit Beispielen", glyph: .preview, isOn: Binding { home.demo } set: { $0 ? session.startPreview() : session.endPreview() })
                }
                if home.demo { Note(text: "Deine eigenen Belege bleiben, wie sie sind.").padding(.top, -12) }
                Panel { PageRow(title: "Über Groschen", glyph: .about, text: Bundle.main.version, route: .about) }
            }
            .padding(.horizontal, Metrics.edge)
            .padding(.top, 8)
            .padding(.bottom, 24)
        }
        .background(Color.paper)
        .navigationTitle("Einstellungen")
        .navigationBarTitleDisplayMode(.inline)
        .task(id: store.revision) { room = await store.room() }
    }
}

extension Home {
    /// Where this iPhone stands with the server, in a word or two.
    var connection: String {
        if alone, !demo { return "Nicht gekoppelt" }
        switch standing {
        case .waiting: return "Wartet auf Freigabe"
        case .blocked: return "Gesperrt"
        case .new, .ready: return online || demo ? "Verbunden" : "Keine Verbindung"
        }
    }
}

/// Leads to a page of its own; on the right what stands there.
struct PageRow: View {
    // large type: the words need the room of the symbol
    @Environment(\.dynamicTypeSize) private var size
    let title: String
    let glyph: Glyph
    var text = ""
    let route: Route
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        NavigationLink(value: route) {
            HStack(spacing: 12) {
                if !size.isAccessibilitySize { glyph.image.frame(width: column).accessibilityHidden(true) }
                let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 12))
                layout {
                    Text(title).fontWeight(.semibold).frame(maxWidth: .infinity, alignment: .leading)
                    if !text.isEmpty { Text(text).foregroundStyle(.muted).monospacedDigit() }
                }
                Glyph.forward.image.font(.text(.footnote)).foregroundStyle(.muted).accessibilityHidden(true)
            }
            .foregroundStyle(.ink)
            .rowInset()
            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
            .contentShape(.rect)
        }
        .buttonStyle(.pressed)
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isButton)
        .accessibilityLabel(title)
        .accessibilityValue(text)
    }
}

struct SwitchRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let title: String
    var glyph: Glyph?
    @Binding var isOn: Bool
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        Toggle(isOn: $isOn) {
            HStack(spacing: 12) {
                if let glyph, !size.isAccessibilitySize { glyph.image.frame(width: column).accessibilityHidden(true) }
                Text(title).fontWeight(.semibold)
            }
        }
        .tint(.done)
        .foregroundStyle(.ink)
        .rowInset()
        .frame(minHeight: 56)
    }
}

/// Does something at once, or after a question.
struct ActionRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let title: String
    let glyph: Glyph
    var isDangerous = false
    let action: () -> Void
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        Button(action: action) {
            HStack(spacing: 12) {
                if !size.isAccessibilitySize { glyph.image.frame(width: column).accessibilityHidden(true) }
                Text(title).fontWeight(.semibold)
            }
            .foregroundStyle(isDangerous ? Color.danger : .actionText)
            .rowInset()
            .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
            .contentShape(.rect)
        }
        .buttonStyle(.pressed)
    }
}

/// What one should know about the rows above.
struct Note: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.text(.subheadline))
            .foregroundStyle(.muted)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
            .padding(.vertical, 8)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A page of the settings.
struct SettingsPage<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { content }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, Metrics.edge)
                .padding(.top, 8)
                .padding(.bottom, 24)
        }
        .background(Color.paper)
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
    }
}
