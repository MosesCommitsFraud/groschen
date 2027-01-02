import SwiftUI

/// Which version this is, and where to read more.
struct AboutScreen: View {
    /// The same pages as in the App Store.
    private static let pages = "https://github.com/MosesCommitsFraud/groschen/blob/main/docs/"

    var body: some View {
        SettingsPage(title: "Über Groschen") {
            ValueRow(label: "Version", text: Bundle.main.version, action: nil)
            Panel {
                OutsideRow(title: "Datenschutz", glyph: .privacy, address: Self.pages + "PRIVACY.de.md")
                OutsideRow(title: "Hilfe", glyph: .question, address: Self.pages + "HELP.de.md")
                PageRow(title: "Lizenzen", glyph: .document, route: .licences)
            }
            .padding(.top, 10)
        }
    }
}

/// Opens a page in the browser.
private struct OutsideRow: View {
    @Environment(\.dynamicTypeSize) private var size
    let title: String
    let glyph: Glyph
    let address: String
    @ScaledMetric(relativeTo: .body) private var column = 30

    var body: some View {
        if let url = URL(string: address) {
            Link(destination: url) {
                HStack(spacing: 12) {
                    if !size.isAccessibilitySize { glyph.image.frame(width: column).accessibilityHidden(true) }
                    Text(title).fontWeight(.semibold).frame(maxWidth: .infinity, alignment: .leading)
                    Glyph.outside.image.font(.text(.footnote)).foregroundStyle(.muted).accessibilityHidden(true)
                }
                .foregroundStyle(.ink)
                .rowInset()
                .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.pressed)
        }
    }
}
