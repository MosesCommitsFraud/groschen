import SwiftUI
import UIKit

/// The licences of the typeface, the icons and the libraries in the app, which they ask to be shown.
struct LicencesScreen: View {
    private static func text(_ name: String) -> String {
        Bundle.main.url(forResource: name, withExtension: "txt").flatMap { try? String(contentsOf: $0, encoding: .utf8) } ?? ""
    }

    var body: some View {
        LongText(text: ["OFL-FamiljenGrotesk", "LICENSE", "LICENSES-RUST"].map(Self.text).joined(separator: "\n\n"))
            .ignoresSafeArea(edges: .bottom)
            .navigationTitle("Lizenzen")
            .navigationBarTitleDisplayMode(.inline)
    }
}

/// SwiftUI lays out a text as a whole, which takes seconds for hundreds of pages.
private struct LongText: UIViewRepresentable {
    let text: String

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        view.isEditable = false
        view.adjustsFontForContentSizeCategory = true
        view.font = .preferredFont(forTextStyle: .footnote)
        view.textColor = .secondaryLabel
        view.textContainerInset = UIEdgeInsets(top: 12, left: Metrics.margin - 5, bottom: 40, right: Metrics.margin - 5)
        view.text = text
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {}
}
