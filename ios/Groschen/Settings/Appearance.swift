import SwiftUI

/// Light or dark, or as the iPhone is set.
enum Appearance: String, CaseIterable, Identifiable {
    case system, light, dark

    static let key = "appearance"
    static var current: Appearance { UserDefaults.standard.string(forKey: key).flatMap(Appearance.init) ?? .system }

    var id: Self { self }

    var name: String {
        switch self {
        case .system: "Automatisch"
        case .light: "Hell"
        case .dark: "Dunkel"
        }
    }

    /// Light or dark, as it comes out. A sheet over the page for the amount has to be told: that page is always light, and
    /// the sheet would take that over.
    static var scheme: ColorScheme {
        switch current {
        case .light: .light
        case .dark: .dark
        case .system: UIApplication.shared.connectedScenes.compactMap { ($0 as? UIWindowScene)?.traitCollection.userInterfaceStyle }.first == .dark ? .dark : .light
        }
    }

    var style: UIUserInterfaceStyle {
        switch self {
        case .system: .unspecified
        case .light: .light
        case .dark: .dark
        }
    }
}

/// Sets it for the windows: SwiftUI's own setting belongs to the page for the amount, which is always light.
struct AppearanceHost: ViewModifier {
    @Environment(\.scenePhase) private var phase
    @AppStorage(Appearance.key) private var appearance = Appearance.system

    func body(content: Content) -> some View {
        content
            .onChange(of: appearance, initial: true) { apply() }
            // at the very start there may be no window yet
            .onChange(of: phase) { apply() }
    }

    private func apply() {
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows where window.overrideUserInterfaceStyle != appearance.style { window.overrideUserInterfaceStyle = appearance.style }
        }
    }
}

struct AppearanceRow: View {
    @Environment(\.dynamicTypeSize) private var size
    @AppStorage(Appearance.key) private var appearance = Appearance.system
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        Menu {
            Picker("Darstellung", selection: $appearance) {
                ForEach(Appearance.allCases) { Text($0.name).tag($0) }
            }
        } label: {
            HStack(spacing: 12) {
                if !size.isAccessibilitySize { Glyph.look.image.frame(width: column) }
                let layout = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 12))
                layout {
                    Text("Darstellung").fontWeight(.semibold).frame(maxWidth: .infinity, alignment: .leading)
                    Text(appearance.name).foregroundStyle(.muted)
                }
                Glyph.choose.image.font(.text(.footnote)).foregroundStyle(.muted)
            }
            .foregroundStyle(.ink)
            .rowInset()
            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
            .contentShape(.rect)
        }
        .menuOrder(.fixed)
        .accessibilityLabel("Darstellung")
        .accessibilityValue(appearance.name)
    }
}
