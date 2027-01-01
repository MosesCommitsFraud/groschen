import GroschenCore
import SwiftUI

/// What it was, how much, and how far it has come. Its colour says whether the person has to do something, and what that is
/// can be done right here.
struct ReceiptHead: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(\.dynamicTypeSize) private var size
    let receipt: ReceiptInfo
    let bar: CGFloat
    let change: (ReceiptStep) -> Void

    var body: some View {
        let state = receipt.coin, isOpen = !receipt.closed
        Block(state: state, bar: bar) {
            VStack(alignment: .leading, spacing: 14) {
                let sides = size.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(alignment: .center, spacing: 14))
                sides {
                    Tappable(isEnabled: isOpen) { change(.category) } label: {
                        Coin(glyph: .category(receipt.field(.category).raw), state: state, size: 64, ground: state.ground)
                    }
                    .accessibilityHidden(true)
                    Tappable(isEnabled: isOpen) { change(.text(.what)) } label: { title }
                }
                amount
                ReceiptNotes(receipt: receipt)
            }
        }
    }

    private var title: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(receipt.title).font(.body.weight(.semibold)).lineLimit(size.isAccessibilitySize ? 4 : 2)
            Text([receipt.field(.merchant).raw, receipt.statusWord].filter { !$0.isEmpty && $0 != receipt.title }.joined(separator: ", ")).opacity(0.8)
        }
        .font(.subheadline)
        .multilineTextAlignment(.leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var amount: some View {
        let gross = receipt.field(.gross), euro = receipt.field(.euro).text
        if !gross.text.isEmpty || !receipt.closed && receipt.coin != .reading {
            Tappable(isEnabled: !receipt.closed) { capture.entry = .amount(receipt.id) } label: {
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(gross.text.isEmpty ? "0,00" : gross.text)
                            .font(.wide(46))
                            .lineLimit(1)
                            .minimumScaleFactor(0.5)
                            .contentTransition(.numericText())
                            .animation(.snappy, value: gross.text)
                            .opacity(gross.text.isEmpty ? 0.5 : 1)
                        // that it can be changed shows nowhere else
                        if !receipt.closed { Glyph.pencil.image.font(.body).opacity(0.7) }
                    }
                    if receipt.foreign, !euro.isEmpty { Text(euro).font(.wide(.subheadline)).opacity(0.8) }
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityAddTraits(receipt.closed ? [] : .isButton)
            .accessibilityLabel("Betrag")
            .accessibilityValue(gross.text)
            .accessibilityAction { if !receipt.closed { capture.entry = .amount(receipt.id) } }
        }
    }
}

extension ReceiptInfo {
    /// Nothing for one that simply is open.
    var statusWord: String {
        switch coin {
        case .open: unsent ? "Nicht gesendet" : ""
        case .reading: problem.isEmpty ? statusLabel : "Noch nicht gelesen"
        case .needed: status == .question ? statusLabel : isForHand ? "Ausfüllen" : "Bitte prüfen"
        case .checked, .refunded: statusLabel
        }
    }
}

/// What the admin asks, what is odd, and why it is not read yet.
private struct ReceiptNotes: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    let receipt: ReceiptInfo

    var body: some View {
        let gross = receipt.field(.gross)
        VStack(alignment: .leading, spacing: 12) {
            if receipt.status == .question {
                Answer(question: receipt.question) { text in store.attempt { try store.core.answer(receipt: receipt.id, text: text) } }
            } else if !receipt.answer.isEmpty {
                VStack(alignment: .leading, spacing: 2) {
                    Text(receipt.question).fontWeight(.semibold)
                    Text(receipt.answer).opacity(0.8)
                }
            }
            if receipt.status == .reading, !receipt.problem.isEmpty { Text(receipt.problem) }
            if !gross.doubt.isEmpty {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(gross.doubt)
                    if !receipt.closed { Confirm(receipt: receipt, field: gross) }
                }
            }
            ForEach(receipt.hints, id: \.text) { hint in
                Label(hint.text, glyph: hint.warning ? .attention : .done).opacity(hint.warning ? 1 : 0.8)
            }
            if receipt.isForHand {
                Button("Ausfüllen") { capture.entry = .fill(receipt.id) }.buttonStyle(.onHead)
            }
        }
        .font(.subheadline)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Says that a doubtful value is right.
struct Confirm: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    let field: FieldInfo

    var body: some View {
        Button("Stimmt") { store.attempt { try store.core.confirm(receipt: receipt.id, field: field.field) } }
            .buttonStyle(.word)
            .tint(.onYellow)
            .underline()
            .accessibilityLabel("\(field.label) stimmt")
    }
}

/// The admin's question, and the field for the answer.
struct Answer: View {
    let question: String
    let reply: (String) -> Void
    @State private var answer = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(question).font(.body.weight(.semibold))
            TextField("Antwort", text: $answer, prompt: Text("Antwort").foregroundStyle(Color(white: 0.35)), axis: .vertical)
                .font(.body)
                .lineLimit(1...6)
                .foregroundStyle(Color.onYellow)
                .tint(.onYellow)
                .padding(.horizontal, 14)
                .padding(.vertical, 13)
                .background(.white, in: .rect(cornerRadius: Metrics.field, style: .continuous))
            if !answer.isBlank {
                Button("Antworten") {
                    Keyboard.close()
                    reply(answer)
                }
                .buttonStyle(.onHead)
                .transition(.opacity)
            }
        }
        .animation(.snappy, value: answer.isBlank)
    }
}

/// On the yellow block.
struct HeadButton: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.body.weight(.semibold))
            .foregroundStyle(.cream)
            .frame(maxWidth: .infinity, minHeight: 50)
            .background(Color.onYellow, in: .rect(cornerRadius: Metrics.field, style: .continuous))
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.snappy(duration: 0.12), value: configuration.isPressed)
    }
}

extension ButtonStyle where Self == HeadButton {
    static var onHead: HeadButton { HeadButton() }
}
