import AppIntents
import SwiftUI
import WidgetKit

@main
struct GroschenWidgets: WidgetBundle {
    var body: some Widget {
        OpenSumWidget()
        ScanControl()
        DictateControl()
    }
}

private struct OpenSumWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "open", provider: Provider()) { OpenSum(snapshot: $0.snapshot).containerBackground(Color(uiColor: .systemBackground), for: .widget) }
            .configurationDisplayName("Noch offen")
            .description("Was du noch zurückbekommst.")
            .supportedFamilies([.systemSmall, .accessoryRectangular, .accessoryInline])
    }
}

private struct ScanControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "scan") {
            ControlWidgetButton(action: ScanIntent()) { Label("Beleg scannen", systemImage: "camera") }
        }
        .displayName("Beleg scannen")
    }
}

private struct DictateControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "dictate") {
            ControlWidgetButton(action: DictateIntent()) { Label("Ausgabe diktieren", systemImage: "microphone") }
        }
        .displayName("Ausgabe diktieren")
    }
}

private struct Entry: TimelineEntry {
    let date = Date.now
    let snapshot: Snapshot
}

/// The app says when there is something new, so nothing has to be planned.
private struct Provider: TimelineProvider {
    func placeholder(in context: Context) -> Entry { Entry(snapshot: Snapshot(open: "120,00 €")) }

    func getSnapshot(in context: Context, completion: @escaping (Entry) -> Void) {
        completion(context.isPreview ? placeholder(in: context) : Entry(snapshot: .read()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<Entry>) -> Void) {
        completion(Timeline(entries: [Entry(snapshot: .read())], policy: .never))
    }
}
