import SwiftUI

/// The search above the list with its filters. It is there only while somebody searches.
struct SearchBar: View {
    @Bindable var filters: Filters
    var isFocused: FocusState<Bool>.Binding
    let close: () -> Void

    var body: some View {
        VStack(spacing: 8) {
            HStack(spacing: 8) {
                Glyph.search.image.foregroundStyle(.secondary).accessibilityHidden(true)
                TextField("Suchen", text: $filters.search, prompt: Text("Suchen").foregroundStyle(Color(uiColor: .secondaryLabel)))
                    .focused(isFocused)
                    .submitLabel(.search)
                    .autocorrectionDisabled()
                Button("Suche beenden", glyph: .clear, action: { close() })
                    .labelStyle(.iconOnly)
                    .foregroundStyle(.secondary)
                    .frame(width: 32, height: 44)
            }
            .padding(.horizontal, 18)
            .frame(height: Metrics.control)
            .contentShape(.capsule)
            .onTapGesture { isFocused.wrappedValue = true }
            // the list beneath would make the word in an empty field hard to read
            .glassEffect(.regular.tint(Color.paper.opacity(0.55)).interactive(), in: .capsule)
            .padding(.horizontal, Metrics.edge)
            FilterBar(filters: filters)
        }
        .padding(.bottom, 6)
        // the keyboard would hide what was found
        .onChange(of: filters.chosen) { isFocused.wrappedValue = false }
    }
}
