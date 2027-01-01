import GroschenCore
import SwiftUI

/// An amount is entered on a page of its own: first how much, then what it was and when.
struct EntryPage: View {
    enum Job: Hashable, Identifiable {
        /// An expense without a receipt.
        case new
        /// A receipt that nobody reads: somebody enters what the picture says.
        case fill(String)
        /// Only the amount of a receipt that is there.
        case amount(String)

        var id: Self { self }

        var receipt: String? {
            switch self {
            case .new: nil
            case .fill(let id), .amount(let id): id
            }
        }
    }

    private enum Stage { case amount, details }

    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @Environment(Navigator.self) private var navigator
    @State private var job: Job
    @State private var stage = Stage.amount
    @State private var entry = AmountEntry()
    @State private var refusals = 0
    @State private var currency = "EUR"
    @State private var category = ""
    @State private var what = ""
    @State private var day: Date?
    @State private var picksDay = false
    @State private var picksCategory = false
    @FocusState private var isWriting: Bool

    init(job: Job) { _job = State(initialValue: job) }

    private var receipt: ReceiptInfo? { job.receipt.flatMap { store.receipt($0) } }
    private var pictures: [String] { receipt?.files.flatMap(\.pictures) ?? [] }
    private var isOnlyAmount: Bool { if case .amount = job { true } else { false } }
    /// The one that is to be filled in after this.
    private var next: String? {
        guard case .fill(let id) = job else { return nil }
        return store.home.toFill.first { $0 != id }
    }

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                switch stage {
                case .amount: amount.transition(.move(edge: .leading).combined(with: .opacity))
                case .details: details.transition(.move(edge: .trailing).combined(with: .opacity))
                }
            }
            .foregroundStyle(.onTill)
            .background(Color.till.ignoresSafeArea())
            .navigationTitle(isOnlyAmount ? "Betrag" : job == .new ? "Neue Ausgabe" : "Ausfüllen")
            .navigationBarTitleDisplayMode(.inline)
            .toolbarColorScheme(.dark, for: .navigationBar)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    if stage == .details {
                        Button("Zurück zum Betrag", glyph: .back) { go(to: .amount) }
                    } else {
                        Button("Abbrechen", glyph: .close, role: .close, action: leave)
                    }
                }
                ToolbarItem(placement: .topBarTrailing) { CurrencyMenu(currency: $currency) }
            }
        }
        .sensoryFeedback(.success, trigger: job)
        .onAppear { load() }
        .sheet(isPresented: $picksDay) { DateStep(day: day, latest: .now) { day = $0; return true } }
    }

    private var amount: some View {
        VStack(spacing: 0) {
            if pictures.isEmpty {
                VStack(spacing: 16) {
                    let side = min(120, 48 + 6 * sqrt(CGFloat(entry.cents) / 100))
                    Coin(glyph: .category(category), size: side, ground: .till)
                        .frame(height: 124, alignment: .bottom)
                        .animation(.spring(duration: 0.35, bounce: 0.35), value: side)
                    figure(60)
                    if !isOnlyAmount { categoryButton }
                }
                .frame(maxHeight: .infinity)
            } else {
                PagesPane(pages: pictures).frame(maxHeight: .infinity)
                HStack(spacing: 12) {
                    figure(38)
                    if !isOnlyAmount { categoryButton }
                }
                .padding(.vertical, 8)
            }
            if picksCategory {
                CategoryGrid(category: $category) { withAnimation(.snappy) { picksCategory = false } }
            } else {
                Keypad(entry: $entry, refusals: $refusals, isLow: !pictures.isEmpty, isOnTill: true).padding(.horizontal, Metrics.edge)
                Button(isOnlyAmount ? "Fertig" : "Weiter", action: takeAmount)
                    .buttonStyle(.bigOnTill)
                    .disabled(entry.cents == 0)
                    .padding(.horizontal, Metrics.edge)
                    .padding(.vertical, 10)
            }
        }
    }

    private func figure(_ size: CGFloat) -> some View {
        AmountDisplay(entry: entry, currency: currency, refusals: refusals, size: size)
            .padding(.horizontal, Metrics.margin)
            .contentShape(.rect)
            .onTapGesture { if stage == .details { go(to: .amount) } }
            .contextMenu {
                if stage == .amount, UIPasteboard.general.hasStrings {
                    Button("Einsetzen") { entry = AmountEntry(UIPasteboard.general.string ?? "") }
                }
            }
    }

    private var categoryButton: some View {
        let name = store.choices.categories.first { $0.id == category }?.name
        return Button { withAnimation(.snappy) { picksCategory.toggle() } } label: {
            HStack(spacing: 8) {
                Text(name ?? "Kategorie").lineLimit(1)
                Glyph.choose.image.font(.footnote).accessibilityHidden(true)
            }
            .padding(.horizontal, 16)
            .frame(minHeight: 44)
        }
        .buttonStyle(TillButton())
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .accessibilityLabel("Kategorie")
        .accessibilityValue(name ?? "")
    }

    private var details: some View {
        VStack(spacing: 12) {
            figure(44).frame(maxHeight: .infinity)
            TextField("Was war es?", text: $what, prompt: Text("Was war es?").foregroundStyle(Color.onTill.opacity(0.65)), axis: .vertical)
                .font(.title3.weight(.semibold))
                .tint(.onTill)
                .lineLimit(1...3)
                .focused($isWriting)
                .submitLabel(.done)
                .padding(16)
                .background(Color.onTill.opacity(0.12), in: .rect(cornerRadius: Metrics.key, style: .continuous))
                .onChange(of: what) { _, now in
                    // in a field that grows, return would make a new line
                    guard now.contains("\n") else { return }
                    what = now.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces)
                    isWriting = false
                }
            DayChips(day: day, isOnTill: true, other: { picksDay = true }) { day = $0 }
            Button(next != nil ? "Nächster Beleg" : "Fertig", action: finish)
                .buttonStyle(.bigOnTill)
                .disabled(day == nil || job == .new && what.isBlank && category.isEmpty)
        }
        .padding(.horizontal, Metrics.edge)
        .padding(.bottom, 10)
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    private func load() {
        guard let receipt else {
            day = .now
            return
        }
        entry = AmountEntry(receipt.field(.gross).raw)
        currency = receipt.currency
        category = receipt.field(.category).raw
        what = receipt.field(.what).raw
        day = Date(isoDay: receipt.field(.date).raw)
    }

    private func go(to new: Stage) {
        withAnimation(.snappy) { stage = new }
        isWriting = new == .details && what.isEmpty
    }

    /// Of a receipt it is kept at once: whoever stops here has not typed it in vain.
    private func takeAmount() {
        if let id = job.receipt {
            let values = (currency == receipt?.currency ? [] : [FieldText(field: .currency, text: currency)]) + [FieldText(field: .gross, text: entry.text)]
            guard store.attempt({ try store.core.edit(receipt: id, values: values) }) else { return refusals += 1 }
        }
        if isOnlyAmount { dismiss() } else { go(to: .details) }
    }

    private func finish() {
        Keyboard.close()
        let day = (day ?? .now).isoDay, name = store.choices.categories.first { $0.id == category }?.name ?? ""
        let values = [FieldText(field: .what, text: what.isBlank && job == .new ? name : what), FieldText(field: .date, text: day), FieldText(field: .category, text: category)]
        switch job {
        case .new:
            let amount = [FieldText(field: .currency, text: currency), FieldText(field: .gross, text: entry.text)]
            guard store.add(amount + values) else { return }
        case .fill(let id):
            guard store.attempt({ try store.core.edit(receipt: id, values: values) }) else { return }
        case .amount: break
        }
        if let next {
            withAnimation(.snappy) {
                (job, stage, picksCategory) = (.fill(next), .amount, false)
                load()
            }
        } else {
            navigator.path = []
            dismiss()
        }
    }

    private func leave() {
        // what is there so far can be seen on its page
        if case .fill(let id) = job { navigator.path = [.receipt(id)] }
        dismiss()
    }
}

/// What it was for. It takes the place of the pad until something is chosen.
private struct CategoryGrid: View {
    @Environment(Store.self) private var store
    @Environment(\.dynamicTypeSize) private var size
    @Binding var category: String
    let done: () -> Void

    var body: some View {
        ScrollView {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible(), spacing: 8), count: size.isAccessibilitySize ? 1 : 2), spacing: 8) {
                ForEach(store.choices.categories, id: \.id) { item in
                    let isOn = item.id == category
                    Button {
                        category = item.id
                        done()
                    } label: {
                        HStack(spacing: 11) {
                            Glyph.category(item.id).solid.font(.title3).frame(width: 26).accessibilityHidden(true)
                            Text(item.name).multilineTextAlignment(.leading)
                        }
                        .padding(.horizontal, 14)
                        .frame(maxWidth: .infinity, minHeight: 58, alignment: .leading)
                    }
                    .buttonStyle(TillButton(isChosen: isOn))
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            }
        }
        .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
        .contentMargins(.bottom, 8, for: .scrollContent)
        .frame(height: 350)
        .sensoryFeedback(.selection, trigger: category)
    }
}

/// The currency of an amount; hardly ever another one.
private struct CurrencyMenu: View {
    @Binding var currency: String

    var body: some View {
        Menu {
            Picker("Währung", selection: $currency) {
                ForEach(Currencies.all(with: currency), id: \.id) { Text($0.name).tag($0.id) }
            }
        } label: {
            Text(currency).fontWeight(.semibold)
        }
        .accessibilityLabel("Währung")
        .accessibilityValue(currency)
    }
}

enum Currencies {
    private static let usual = ["EUR", "CHF", "USD", "GBP", "DKK", "SEK", "NOK", "PLN", "CZK", "HUF", "RON", "TRY", "AED", "CNY", "JPY"]

    static func all(with code: String) -> [Choice] {
        (usual.contains(code) ? usual : [code] + usual).map { code in
            Choice(id: code, name: [code, Locale(identifier: "de_DE").localizedString(forCurrencyCode: code)].compactMap(\.self).joined(separator: "  "))
        }
    }
}
