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
    @Environment(\.dynamicTypeSize) private var size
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
            GeometryReader { page in
                VStack(spacing: 0) {
                    till(bar: page.safeAreaInsets.top)
                    switch stage {
                    case .amount: amount.transition(.move(edge: .leading).combined(with: .opacity))
                    case .details: details.transition(.move(edge: .trailing).combined(with: .opacity))
                    }
                }
                .ignoresSafeArea(.container, edges: .top)
            }
            .background(Color.paper.ignoresSafeArea())
            .navigationTitle(isOnlyAmount ? "Betrag" : "Neue Ausgabe")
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

    /// The green part: the picture one reads from, or the coin that grows with the amount, and the amount.
    private func till(bar: CGFloat) -> some View {
        let isSmall = stage == .details
        return VStack(spacing: 0) {
            if pictures.isEmpty {
                let side = min(150, 46 + 6 * sqrt(CGFloat(entry.cents) / 100))
                Coin(glyph: .category(category), size: isSmall ? 46 : side, ground: .till)
                    .animation(.spring(duration: 0.35, bounce: 0.35), value: side)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .padding(.top, bar)
            } else {
                PagesPane(pages: pictures)
                    .padding(.top, bar)
                    .frame(maxHeight: .infinity)
            }
            AmountDisplay(entry: entry, currency: currency, refusals: refusals, size: isSmall || !pictures.isEmpty ? 38 : 56)
                .foregroundStyle(.cream)
                .contentShape(.rect)
                .onTapGesture { if isSmall { go(to: .amount) } }
                .padding(.horizontal, Metrics.margin)
                .padding(.top, 10)
                .padding(.bottom, isSmall || !pictures.isEmpty ? 14 : 24)
        }
        .frame(maxHeight: .infinity)
        .background(Color.brand)
        .clipShape(.block)
        .contextMenu {
            if stage == .amount, UIPasteboard.general.hasStrings {
                Button("Einsetzen") { entry = AmountEntry(UIPasteboard.general.string ?? "") }
            }
        }
    }

    private var amount: some View {
        VStack(spacing: 0) {
            if !isOnlyAmount { CategoryCoins(category: $category) }
            Keypad(entry: $entry, refusals: $refusals, isLow: !pictures.isEmpty)
                .padding(.horizontal, Metrics.edge)
                .padding(.top, isOnlyAmount ? 14 : 0)
            Button(isOnlyAmount ? "Fertig" : "Weiter", action: takeAmount)
                .buttonStyle(.big)
                .disabled(entry.cents == 0)
                .padding(.horizontal, Metrics.edge)
                .padding(.top, 12)
                .padding(.bottom, 8)
        }
    }

    private var details: some View {
        VStack(spacing: 12) {
            TextField("Was war es?", text: $what, axis: .vertical)
                .font(.title3.weight(.semibold))
                .lineLimit(1...3)
                .focused($isWriting)
                .submitLabel(.done)
                .padding(16)
                .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
                .onChange(of: what) { _, now in
                    // in a field that grows, return would make a new line
                    guard now.contains("\n") else { return }
                    what = now.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces)
                    isWriting = false
                }
            DayChips(day: day, other: { picksDay = true }) { day = $0 }
            Button(next != nil ? "Nächster Beleg" : "Fertig", action: finish)
                .buttonStyle(.big)
                .disabled(day == nil || job == .new && what.isBlank && category.isEmpty)
        }
        .padding(.horizontal, Metrics.edge)
        .padding(.top, 14)
        .padding(.bottom, 8)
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
                (job, stage) = (.fill(next), .amount)
                load()
            }
        } else {
            // the coin falls into the heap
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

/// What it was for, as coins to choose from.
private struct CategoryCoins: View {
    @Environment(Store.self) private var store
    @Binding var category: String

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 12) {
                ForEach(store.choices.categories, id: \.id) { item in
                    let isOn = item.id == category
                    Button { category = isOn ? "" : item.id } label: {
                        Coin(glyph: .category(item.id), size: 48, ground: isOn ? .chosen : .paper)
                    }
                    .buttonStyle(.pressed)
                    .accessibilityLabel(item.name)
                    .accessibilityAddTraits(isOn ? .isSelected : [])
                }
            }
            .padding(.vertical, 12)
            .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        }
        .contentMargins(.horizontal, Metrics.edge, for: .scrollContent)
        .scrollIndicators(.hidden)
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
