import GroschenCore
import SwiftUI

/// What it was, how much, and then either the one thing the person has to do or how far it has come.
struct ReceiptHead: View {
    @Environment(Capture.self) private var capture
    let receipt: ReceiptInfo
    let change: (ReceiptStep) -> Void

    var body: some View {
        let isOpen = !receipt.closed
        VStack(spacing: 16) {
            Head(coin: Coin(glyph: .category(receipt.field(.category).raw), state: receipt.coin, size: 92)) {
                Tappable(isEnabled: isOpen) { change(.text(.what)) } label: { title }
            } amount: {
                amount
            }
            ReceiptNotes(receipt: receipt, change: change)
        }
    }

    private var title: some View {
        let parts = [receipt.field(.merchant).raw, receipt.field(.date).text, receipt.statusWord].filter { !$0.isEmpty && $0 != receipt.title }
        return VStack(spacing: 1) {
            Text(receipt.title).font(.figure(.title2, weight: .semibold)).lineLimit(4)
            if !parts.isEmpty { Text(parts.joined(separator: ", ")).foregroundStyle(.muted) }
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var amount: some View {
        let gross = receipt.field(.gross), euro = receipt.field(.euro).text, isOpen = !receipt.closed
        if !gross.text.isEmpty || isOpen && receipt.coin != .reading {
            Tappable(isEnabled: isOpen) { capture.entry = .amount(receipt.id) } label: {
                VStack(spacing: 0) {
                    HeadAmount(text: gross.text.isEmpty ? "0 €" : gross.text)
                        .opacity(gross.text.isEmpty ? 0.4 : 1)
                        // that it can be changed shows nowhere else
                        .overlay(alignment: .trailing) { if isOpen { Glyph.pencil.image.font(.system(size: 17)).foregroundStyle(.muted).offset(x: 28) } }
                        .padding(.horizontal, 32)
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
    /// Only what the steps below do not say.
    var statusWord: String {
        switch coin {
        case .open, .needed, .checked, .refunded, .rejected: unsent ? "nicht gesendet" : ""
        case .reading: problem.isEmpty ? "wird gelesen" : "noch nicht gelesen"
        }
    }

    /// The values somebody has to look at, the amount first.
    var doubts: [FieldInfo] {
        let all: [Field] = [.gross, .merchant, .date, .category, .what, .guests, .occasion, .payment, .tip, .currency, .euro, .trip, .project, .costCenter, .number]
        let taxes = FieldInfo(field: .taxes, label: "Steuer", text: "", raw: "", doubt: taxDoubt, source: nil)
        return (all.map { field($0) } + [taxes]).filter { !$0.doubt.isEmpty }
    }
}

/// What the admin asks, what is doubtful, and why it is not read yet. One after the other: there is never more than one thing to do.
private struct ReceiptNotes: View {
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    let receipt: ReceiptInfo
    let change: (ReceiptStep) -> Void

    var body: some View {
        VStack(spacing: 14) {
            if receipt.status == .question {
                Answer(question: receipt.question) { text in store.attempt { try store.core.answer(receipt: receipt.id, text: text) } }
            } else if receipt.isForHand {
                Button("Ausfüllen") { capture.entry = .fill(receipt.id) }.buttonStyle(.big)
            } else if !receipt.closed, let doubt = receipt.doubts.first {
                Doubt(field: doubt) { correct(doubt.field) } confirm: { store.attempt { try store.core.confirm(receipt: receipt.id, field: doubt.field) } }
            } else if receipt.status == .rejected {
                Rejected(reason: receipt.reason)
            } else {
                Steps(state: receipt.coin, paid: receipt.paid)
            }
            if receipt.status != .question, !receipt.answer.isEmpty { Answered(question: receipt.question, answer: receipt.answer) }
            if receipt.status == .reading, !receipt.problem.isEmpty { Hint(text: receipt.problem, isWarning: true) }
            ForEach(receipt.hints, id: \.text) { Hint(text: $0.text, isWarning: $0.warning) }
        }
    }

    private func correct(_ field: Field) {
        switch field {
        case .gross: capture.entry = .amount(receipt.id)
        case .date: change(.date)
        case .category: change(.category)
        case .payment: change(.payment)
        case .trip: change(.trip)
        case .project: change(.project)
        case .costCenter: change(.costCenter)
        case .currency: change(.currency)
        case .taxes: change(.taxes)
        case .tip, .euro: change(.amount(field))
        default: change(.text(field))
        }
    }
}

/// A value that may be wrong: what it says, why that is doubtful, and the two ways on.
private struct Doubt: View {
    let field: FieldInfo
    let correct: () -> Void
    let confirm: () -> Void

    var body: some View {
        VStack(spacing: 14) {
            VStack(spacing: 2) {
                Text([field.label, field.text].filter { !$0.isEmpty }.joined(separator: ": ")).font(.figure(.title3, weight: .semibold))
                Text(field.doubt).foregroundStyle(.muted)
            }
            .multilineTextAlignment(.center)
            .foregroundStyle(.ink)
            .accessibilityElement(children: .combine)
            HStack(spacing: 10) {
                Button("Ändern", action: correct).buttonStyle(.big(.beside))
                Button("\(field.label) stimmt", action: confirm).buttonStyle(.big)
            }
        }
    }
}

/// Something worth knowing, which asks for nothing.
struct Hint: View {
    let text: String
    let isWarning: Bool

    var body: some View {
        Label(text, glyph: isWarning ? .attention : .done)
            .font(.text(.subheadline))
            .foregroundStyle(.muted)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Metrics.margin - Metrics.edge)
    }
}

/// The last word on it, in the admin's words.
struct Rejected: View {
    let reason: String

    var body: some View {
        VStack(spacing: 2) {
            Text("Abgelehnt").font(.figure(.title3, weight: .semibold)).foregroundStyle(.ink)
            Text(reason).foregroundStyle(.muted)
        }
        .multilineTextAlignment(.center)
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .combine)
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
        .font(.text(.subheadline))
        .frame(maxWidth: .infinity, alignment: .leading)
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
        VStack(spacing: 10) {
            Text(question).font(.figure(.title3, weight: .semibold)).foregroundStyle(.ink).padding(.bottom, 2)
            TextField("Antwort", text: $answer, prompt: Text("Antwort").foregroundStyle(Color.muted), axis: .vertical)
                .fontWeight(.medium)
                .lineLimit(1...6)
                .padding(.horizontal, 18)
                .padding(.vertical, 18)
                .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
            Button("Antworten") {
                Keyboard.close()
                reply(answer)
            }
            .buttonStyle(.big)
            .disabled(answer.isBlank)
        }
        .multilineTextAlignment(.center)
    }
}
