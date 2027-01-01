import AppIntents
import SwiftUI
import WidgetKit

struct OpenSum: View {
    @Environment(\.widgetFamily) private var family
    let snapshot: Snapshot

    private var question: String? {
        switch snapshot.questions {
        case 0: nil
        case 1: "1 Rückfrage"
        default: "\(snapshot.questions) Rückfragen"
        }
    }

    var body: some View {
        switch family {
        case .accessoryInline:
            Text(snapshot.open.isEmpty ? "Groschen" : "\(snapshot.open) offen").privacySensitive()
        case .accessoryRectangular:
            VStack(alignment: .leading, spacing: 1) {
                Text(snapshot.open.isEmpty ? "Groschen" : "Noch offen").font(.caption)
                Text(snapshot.open.isEmpty ? "Beleg scannen" : snapshot.open).font(.title3.weight(.semibold)).monospacedDigit().privacySensitive()
                if let question { Text(question).font(.caption) }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        default:
            SmallSum(snapshot: snapshot, question: question)
        }
    }
}

private struct SmallSum: View {
    let snapshot: Snapshot
    let question: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(snapshot.open.isEmpty ? "Groschen" : "Noch offen").font(.subheadline).foregroundStyle(.muted)
            if !snapshot.open.isEmpty {
                Text(snapshot.open)
                    .font(.figure(.title2, weight: .semibold))
                    .foregroundStyle(.ink)
                    .minimumScaleFactor(0.6)
                    .lineLimit(1)
                    .privacySensitive()
            }
            if let question { Text(question).font(.caption.weight(.medium)).foregroundStyle(Color.actionText) }
            Spacer(minLength: 0)
            HStack(spacing: 10) {
                QuickButton(label: "Beleg scannen", glyph: .camera, intent: ScanIntent())
                QuickButton(label: "Ausgabe diktieren", glyph: .microphone, intent: DictateIntent())
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }
}

private struct QuickButton<I: AppIntent>: View {
    let label: String
    let glyph: Glyph
    let intent: I

    var body: some View {
        Button(intent: intent) {
            glyph.image
                .font(.body.weight(.medium))
                .foregroundStyle(Color.onAction)
                .frame(maxWidth: .infinity, minHeight: 42)
                .background(Color.action, in: .rect(cornerRadius: Metrics.field, style: .continuous))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}
