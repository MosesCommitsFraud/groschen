import SwiftUI

/// Fills the page, and scrolls as soon as large type needs more room than there is, instead of cutting the text off.
struct FullPage<Content: View>: View {
    @ViewBuilder let content: Content

    var body: some View {
        GeometryReader { page in
            ScrollView {
                content
                    .frame(maxWidth: .infinity, minHeight: page.size.height)
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollIndicators(.hidden)
        }
    }
}
