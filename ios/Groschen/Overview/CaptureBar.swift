import SwiftUI

enum CaptureKind: CaseIterable, Identifiable {
    case photo, file, dictation, byHand

    var id: Self { self }

    var label: String {
        switch self {
        case .photo: "Foto"
        case .file: "Datei"
        case .dictation: "Diktat"
        case .byHand: "Ohne Beleg"
        }
    }

    var icon: String {
        switch self {
        case .photo: "camera"
        case .file: "folder"
        case .dictation: "microphone"
        case .byHand: "square.and.pencil"
        }
    }
}

/// The search at the bottom of the list, with room for the plus beside it.
struct SearchBar: View {
    @Binding var search: String
    @FocusState private var searching: Bool

    var body: some View {
        SearchField(text: $search, isFocused: $searching)
            .padding(.leading, Metrics.margin)
            .padding(.trailing, Metrics.margin + Metrics.control + 10)
            .padding(.bottom, 4)
    }
}

/// The plus beside the search; it grows into its menu. It lies over the whole page and not in the bar with the search:
/// what reaches out of a bar can be seen but not touched.
struct CaptureMenu: View {
    @Environment(Capture.self) private var capture
    @State private var open = false

    var body: some View {
        ZStack(alignment: .bottomTrailing) {
            if open {
                // anything beside the open menu closes it and does nothing else
                Color.black.opacity(0.001)
                    .ignoresSafeArea()
                    .onTapGesture { open = false }
                    .accessibilityHidden(true)
            }
            PlusMenu(open: $open) { capture.start($0) }
                .padding(.horizontal, Metrics.margin)
                .padding(.bottom, 4)
        }
        .animation(.bouncy(duration: 0.4, extraBounce: 0.05), value: open)
        .onDisappear { open = false }
        .onAppear {
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "plus") { open = true }
            #endif
        }
    }
}

private struct SearchField: View {
    @Binding var text: String
    var isFocused: FocusState<Bool>.Binding

    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
            TextField("Suchen", text: $text, prompt: Text("Suchen").foregroundStyle(Color(uiColor: .secondaryLabel)))
                .focused(isFocused)
                .submitLabel(.search)
                .autocorrectionDisabled()
            if isFocused.wrappedValue || !text.isEmpty {
                Button("Suche beenden", systemImage: "xmark.circle.fill") {
                    text = ""
                    isFocused.wrappedValue = false
                }
                .labelStyle(.iconOnly)
                .foregroundStyle(.secondary)
                .frame(width: 32, height: 44)
            }
        }
        .padding(.horizontal, 18)
        .frame(height: Metrics.control)
        .contentShape(.capsule)
        .onTapGesture { isFocused.wrappedValue = true }
        // the list beneath would make the word in an empty field hard to read
        .glassEffect(.regular.tint(Color(uiColor: .systemBackground).opacity(0.55)).interactive(), in: .capsule)
    }
}

/// The plus and its menu are the same piece of glass: one turns into the other.
private struct PlusMenu: View {
    @Binding var open: Bool
    let pick: (CaptureKind) -> Void
    @Namespace private var glass
    @ScaledMetric private var width: CGFloat = 216

    var body: some View {
        GlassEffectContainer {
            if open {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(CaptureKind.allCases.reversed()) { kind in
                        Button {
                            open = false
                            pick(kind)
                        } label: {
                            Label(kind.label, systemImage: kind.icon)
                                .labelStyle(MenuRowLabel())
                                .frame(maxWidth: .infinity, minHeight: 50, alignment: .leading)
                                .contentShape(.rect)
                        }
                    }
                }
                .buttonStyle(.plain)
                .padding(.vertical, 8)
                .padding(.horizontal, 22)
                .frame(width: min(width, 320))
                .glassEffect(.regular.interactive(), in: .rect(cornerRadius: 30))
                .glassEffectID("plus", in: glass)
                .accessibilityAddTraits(.isModal)
                .accessibilityAction(.escape) { open = false }
            } else {
                Button("Neue Ausgabe", systemImage: "plus") {
                    Keyboard.close()
                    open = true
                }
                .labelStyle(.iconOnly)
                .font(.title2.weight(.medium))
                .foregroundStyle(.onAccent)
                .dynamicTypeSize(...DynamicTypeSize.xxLarge) // the circle does not grow with it
                .frame(width: Metrics.control, height: Metrics.control)
                .contentShape(.circle)
                .buttonStyle(.plain)
                .glassEffect(.regular.tint(.accentColor).interactive(), in: .circle)
                .glassEffectID("plus", in: glass)
            }
        }
        .fixedSize()
        .sensoryFeedback(.impact(weight: .light), trigger: open) { _, now in now }
    }
}

/// Icons of different widths, words in one line.
private struct MenuRowLabel: LabelStyle {
    @ScaledMetric private var column: CGFloat = 28

    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 14) {
            configuration.icon.font(.title3).foregroundStyle(.tint).frame(width: column)
            configuration.title.font(.body.weight(.medium))
        }
    }
}
