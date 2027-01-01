import SwiftUI

struct Toast: Equatable, Identifiable {
    let id = UUID()
    let text: String
    /// Takes back what the text says.
    let undo: (() -> Void)?

    static func == (a: Toast, b: Toast) -> Bool { a.id == b.id }
}

/// Floats over the page after a step that can be taken back.
struct ToastView: View {
    @Environment(Store.self) private var store
    @Environment(\.accessibilityVoiceOverEnabled) private var voiceOver

    var body: some View {
        ZStack {
            if let toast = store.toast {
                HStack(spacing: 16) {
                    Text(toast.text)
                    if let undo = toast.undo {
                        Button("Rückgängig") {
                            undo()
                            store.toast = nil
                        }
                        .buttonStyle(.word)
                        .tint(.actionText)
                    }
                }
                .font(.text(.subheadline))
                .padding(.horizontal, 20)
                .frame(minHeight: 48)
                .glassEffect(.regular.interactive())
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .task(id: toast.id) {
                    guard (try? await Task.sleep(for: .seconds(voiceOver ? 20 : 5))) != nil, store.toast?.id == toast.id else { return }
                    store.toast = nil
                }
            }
        }
        .animation(.snappy, value: store.toast)
    }
}
