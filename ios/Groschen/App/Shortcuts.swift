import AppIntents

/// For Siri, Spotlight, the Shortcuts app and the Action button.
struct Shortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: ScanIntent(),
            phrases: ["Beleg scannen mit \(.applicationName)", "\(.applicationName) Beleg scannen"],
            shortTitle: "Beleg scannen",
            systemImageName: "camera")
        AppShortcut(
            intent: DictateIntent(),
            phrases: ["Ausgabe diktieren mit \(.applicationName)", "\(.applicationName) Diktat"],
            shortTitle: "Ausgabe diktieren",
            systemImageName: "microphone")
    }
}
