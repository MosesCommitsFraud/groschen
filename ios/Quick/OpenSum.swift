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
            Text(snapshot.open.isEmpty ? "Groschen" : "Noch offen").font(.subheadline).foregroundStyle(.secondary)
            if !snapshot.open.isEmpty {
                Text(snapshot.open)
                    .font(.title2.weight(.semibold))
                    .monospacedDigit()
                    .minimumScaleFactor(0.6)
                    .lineLimit(1)
                    .privacySensitive()
            }
            if let question { Text(question).font(.caption.weight(.medium)).foregroundStyle(.attention) }
            Spacer(minLength: 0)
            HStack(spacing: 10) {
                QuickButton(label: "Beleg scannen", icon: "camera.fill", intent: ScanIntent())
                QuickButton(label: "Ausgabe diktieren", icon: "microphone.fill", intent: DictateIntent())
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
    }
}

private struct QuickButton<I: AppIntent>: View {
    let label: String
    let icon: String
    let intent: I

    var body: some View {
        Button(intent: intent) {
            Image(systemName: icon)
                .font(.body.weight(.medium))
                .foregroundStyle(Color.accentColor)
                .frame(maxWidth: .infinity, minHeight: 42)
                .background(Color.accentColor.opacity(0.14), in: .capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}
