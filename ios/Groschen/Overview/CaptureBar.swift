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

/// Search and plus, in one line over the list. The plus grows into its menu.
struct CaptureBar: View {
    @Environment(Capture.self) private var capture
    @Binding var search: String
    @FocusState private var searching: Bool
    @State private var open = false

    var body: some View {
        HStack(spacing: 10) {
            SearchField(text: $search, isFocused: $searching)
            // the menu hangs on this corner and may be larger than the bar
            Color.clear
                .frame(width: Metrics.control, height: Metrics.control)
                .overlay(alignment: .bottomTrailing) { PlusMenu(open: $open) { capture.start($0) } }
        }
        .padding(.horizontal, Metrics.margin)
        .padding(.bottom, 4)
        .background {
            MenuCurtain(open: $open)
        }
        .animation(.bouncy(duration: 0.4, extraBounce: 0.05), value: open)
        .onAppear {
            #if DEBUG
            if UserDefaults.standard.bool(forKey: "plus") { open = true }
            #endif
        }
    }
}

/// Anything beside the open menu closes it.
private struct MenuCurtain: View {
    @Binding var open: Bool

    var body: some View {
        if open {
            Color.black.opacity(0.001)
                .frame(width: 2000, height: 4000)
                .onTapGesture { open = false }
                .accessibilityHidden(true)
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
