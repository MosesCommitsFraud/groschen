import GroschenCore
import SwiftUI

/// What it was, how much, and below it what the person has to do. There is never more than one colour for that.
struct ReceiptHead: View {
    @Environment(Capture.self) private var capture
    let receipt: ReceiptInfo
    let change: (ReceiptStep) -> Void

    var body: some View {
        let isOpen = !receipt.closed
        VStack(alignment: .leading, spacing: 0) {
            Head(coin: Coin(glyph: .category(receipt.field(.category).raw), state: receipt.coin, size: 48)) {
                Tappable(isEnabled: isOpen) { change(.text(.what)) } label: { title }
            } amount: {
                amount
            }
            ReceiptNotes(receipt: receipt)
        }
    }

    private var title: some View {
        let parts = [receipt.field(.merchant).raw, receipt.statusWord].filter { !$0.isEmpty && $0 != receipt.title }
        return VStack(alignment: .leading, spacing: 1) {
            Text(receipt.title).font(.title3.weight(.semibold)).lineLimit(4)
            if !parts.isEmpty { Text(parts.joined(separator: ", ")).foregroundStyle(.muted) }
        }
        .multilineTextAlignment(.leading)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var amount: some View {
        let gross = receipt.field(.gross), euro = receipt.field(.euro).text, isOpen = !receipt.closed
        if !gross.text.isEmpty || isOpen && receipt.coin != .reading {
            Tappable(isEnabled: isOpen) { capture.entry = .amount(receipt.id) } label: {
                VStack(alignment: .leading, spacing: 0) {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Text(gross.text.isEmpty ? "0,00" : gross.text)
                            .font(.figure(44))
                            .tracking(-0.8)
                            .lineLimit(1)
                            .minimumScaleFactor(0.5)
                            .contentTransition(.numericText())
                            .animation(.snappy, value: gross.text)
                            .opacity(gross.text.isEmpty ? 0.4 : 1)
                        // that it can be changed shows nowhere else
                        if isOpen { Glyph.pencil.image.foregroundStyle(.muted) }
                    }
                    if receipt.foreign, !euro.isEmpty { Text(euro).monospacedDigit().foregroundStyle(.muted) }
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityAddTraits(isOpen ? .isButton : [])
            .accessibilityLabel("Betrag")
            .accessibilityValue(gross.text)
            .accessibilityAction { if isOpen { capture.entry = .amount(receipt.id) } }
        }
    }
}

extension ReceiptInfo {
    /// Nothing for one that simply is open, or where the card below says it.
    var statusWord: String {
        switch coin {
        case .open, .needed: unsent ? "nicht gesendet" : ""
        case .reading: problem.isEmpty ? "wird gelesen" : "noch nicht gelesen"
        case .checked, .refunded: statusLabel.lowercased()
        }
    }

    /// The values somebody has to look at, the amount first.
    var doubts: [FieldInfo] {
        let all: [Field] = [.gross, .merchant, .date, .category, .what, .guests, .occasion, .payment, .tip, .currency, .euro, .trip, .project, .costCenter, .number]
        let taxes = FieldInfo(field: .taxes, label: "Steuer", text: "", raw: "", doubt: taxDoubt, source: nil)
        return (all.map { field($0) } + [taxes]).filter { !$0.doubt.isEmpty }
    }
}

/// What the admin asks, what is doubtful, and why it is not read yet.
private struct ReceiptNotes: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    let receipt: ReceiptInfo

    var body: some View {
        let doubts = receipt.closed ? [] : receipt.doubts
        VStack(alignment: .leading, spacing: 10) {
            if receipt.status == .question {
                Answer(question: receipt.question) { text in store.attempt { try store.core.answer(receipt: receipt.id, text: text) } }
            } else if !receipt.answer.isEmpty {
                Answered(question: receipt.question, answer: receipt.answer)
            }
            if !doubts.isEmpty {
                TodoCard {
                    ForEach(doubts, id: \.field) { field in
                        Beside {
                            Text(field.doubt).fontWeight(.medium).frame(maxWidth: .infinity, alignment: .leading)
                            Button("Stimmt") { store.attempt { try store.core.confirm(receipt: receipt.id, field: field.field) } }
                                .buttonStyle(TodoButton())
                                .accessibilityLabel("\(field.label) stimmt")
                        }
                    }
                }
            }
            if receipt.isForHand {
                Button("Ausfüllen") { capture.entry = .fill(receipt.id) }.buttonStyle(.big)
            }
            if receipt.status == .reading, !receipt.problem.isEmpty { Hint(text: receipt.problem, isWarning: true) }
            ForEach(receipt.hints, id: \.text) { Hint(text: $0.text, isWarning: $0.warning) }
        }
        .padding(.top, 8)
    }
}

/// Something worth knowing, which asks for nothing.
struct Hint: View {
    let text: String
    let isWarning: Bool

    var body: some View {
        Label(text, glyph: isWarning ? .attention : .done)
            .font(.subheadline)
            .foregroundStyle(.muted)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
    }
}

struct Answered: View {
    let question: String
    let answer: String

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(question).foregroundStyle(.muted)
            Text(answer).foregroundStyle(.ink)
        }
        .font(.subheadline)
        .padding(.horizontal, Metrics.margin - Metrics.edge)
        .accessibilityElement(children: .combine)
    }
}

/// The admin's question, and the field for the answer.
struct Answer: View {
    let question: String
    let reply: (String) -> Void
    @State private var answer = ""

    var body: some View {
        TodoCard {
            Text(question).fontWeight(.semibold)
            TextField("Antwort", text: $answer, axis: .vertical)
                .lineLimit(1...6)
                .padding(.horizontal, 14)
                .padding(.vertical, 13)
                .background(Color.paper, in: .rect(cornerRadius: Metrics.field, style: .continuous))
            if !answer.isBlank {
                Button("Antworten") {
                    Keyboard.close()
                    reply(answer)
                }
                .buttonStyle(TodoButton())
                .transition(.opacity)
            }
        }
        .animation(.snappy, value: answer.isBlank)
    }
}
