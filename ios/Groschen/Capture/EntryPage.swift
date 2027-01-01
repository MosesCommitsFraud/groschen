import GroschenCore
import SwiftUI

/// How much it was, on a page that is nothing but that. What it was for follows in a sheet, and then the page says that it is done.
struct EntryPage: View {
    enum Job: Hashable, Identifiable {
        /// An expense without a receipt. The app starts with this.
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

    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var size
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    @Environment(Navigator.self) private var navigator
    @State private var job: Job
    @State private var entry = AmountEntry()
    @State private var refusals = 0
    @State private var currency = "EUR"
    @State private var purpose = Purpose()
    @State private var asksPurpose = false
    /// What has just been entered.
    @State private var done: Done?

    init(job: Job) { _job = State(initialValue: job) }

    private var receipt: ReceiptInfo? { job.receipt.flatMap { store.receipt($0) } }
    private var pictures: [String] { receipt?.files.flatMap(\.pictures) ?? [] }
    /// The one that is to be filled in after this.
    private var next: String? {
        guard case .fill(let id) = job else { return nil }
        return store.home.toFill.first { $0 != id }
    }

    /// In its tab with nothing above it. What opens above it follows the phone, light or dark.
    private var isAlone: Bool {
        job == .new && navigator.page == .entry && navigator.path.isEmpty && !asksPurpose
            && !capture.scans && !capture.picks && capture.entry == nil
    }

    var body: some View {
        ZStack {
            Color.action.ignoresSafeArea()
            if let done {
                DonePage(done: done, button: next == nil ? "Fertig" : "Nächster Beleg", action: goOn)
            } else {
                amount.transition(.opacity)
            }
        }
        .foregroundStyle(.onAction)
        .navigationTitle(title)
        .toolbar(removing: job == .new ? .title : nil)
        .navigationBarTitleDisplayMode(.inline)
        // the page is as light in the dark
        .toolbarBackground(Color.action, for: .navigationBar)
        .toolbarBackgroundVisibility(.visible, for: .navigationBar)
        .toolbarColorScheme(.light, for: .navigationBar, .tabBar)
        // in a tab that is not enough for the clock, which would be white
        .preferredColorScheme(isAlone ? .light : nil)
        .toolbarVisibility(done == nil ? .automatic : .hidden, for: .navigationBar, .tabBar)
        .toolbar {
            if job == .new {
                ToolbarItem(placement: .topBarLeading) {
                    NavigationLink(value: Route.trips) { Label("Reisen", glyph: .suitcase) }
                        // how many of them an admin has a question about
                        .badge(store.trips.count { $0.status == .question })
                }
                ToolbarItem(placement: .topBarTrailing) { Button("Diktat", glyph: .microphone) { capture.start(.dictation) } }
            } else {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", glyph: .close, role: .close, action: leave) }
            }
            ToolbarItem(placement: .topBarTrailing) {
                Menu("Mehr", glyph: .more) {
                    if job == .new { Button("Datei", glyph: .file) { capture.start(.file) } }
                    Picker("Währung", selection: $currency) {
                        ForEach(Currencies.all(with: currency), id: \.id) { Text($0.name).tag($0.id) }
                    }
                    .pickerStyle(.menu)
                }
            }
        }
        .sensoryFeedback(.success, trigger: done) { _, now in now != nil }
        .onAppear { if entry.isEmpty { load() } }
        .sheet(isPresented: $asksPurpose) {
            PurposeSheet(amount: "\(entry.shown) \(currencySign(currency))", isNew: job == .new, purpose: $purpose, save: save).tint(.ink)
        }
    }

    private var title: String {
        switch job {
        case .new: "Eintragen"
        case .fill: "Ausfüllen"
        case .amount: "Betrag"
        }
    }

    private var amount: some View {
        VStack(spacing: 0) {
            if pictures.isEmpty {
                // the sheet says it again, and would cut it in half
                figure(nil).frame(maxHeight: .infinity).opacity(asksPurpose ? 0 : 1).animation(.easeOut(duration: 0.15), value: asksPurpose)
            } else {
                PagesPane(pages: pictures).frame(maxHeight: .infinity)
                figure(48).padding(.vertical, 4)
            }
            if job == .new, capture.dictation.isActive {
                DictationBar(dictation: capture.dictation).padding(.horizontal, -Metrics.edge)
            } else {
                Keypad(entry: $entry, refusals: $refusals, isLow: !pictures.isEmpty)
                HStack(spacing: 10) {
                    if job == .new {
                        // there is no room for the word beside the other
                        let isLarge = size.isAccessibilitySize
                        Button { capture.start(.photo) } label: {
                            if isLarge { Glyph.camera.image.accessibilityLabel("Scannen") } else { Label("Scannen", glyph: .camera) }
                        }
                        .buttonStyle(.big(.besideOnAction))
                    }
                    if case .amount = job {
                        Button("Fertig") { if keepAmount() { dismiss() } }.buttonStyle(.big(.onAction))
                    } else {
                        Button("Weiter") { if keepAmount() { asksPurpose = true } }.buttonStyle(.big(.onAction))
                    }
                }
            }
        }
        .padding(.horizontal, Metrics.edge)
        .padding(.bottom, 12)
    }

    private func figure(_ size: CGFloat?) -> some View {
        AmountDisplay(entry: entry, currency: currency, refusals: refusals, size: size)
            .contentShape(.rect)
            .contextMenu {
                if UIPasteboard.general.hasStrings {
                    Button("Einsetzen") { entry = AmountEntry(UIPasteboard.general.string ?? "") }
                }
            }
    }

    private func load() {
        purpose = Purpose()
        guard let receipt else {
            purpose.day = .now
            #if DEBUG
            // launch arguments for screenshots: -typed 18,50 -opens purpose
            entry = AmountEntry(UserDefaults.standard.string(forKey: "typed") ?? "")
            if Launch.opens("purpose") { asksPurpose = true }
            #endif
            return
        }
        entry = AmountEntry(receipt.field(.gross).raw)
        currency = receipt.currency
        purpose = Purpose(category: receipt.field(.category).raw, what: receipt.field(.what).raw, guests: receipt.field(.guests).raw, day: Date(isoDay: receipt.field(.date).raw))
    }

    /// Of a receipt it is kept at once: whoever stops here has not typed it in vain.
    private func keepAmount() -> Bool {
        guard !entry.isZero else {
            refusals += 1
            return false
        }
        guard let id = job.receipt else { return true }
        let values = (currency == receipt?.currency ? [] : [FieldText(field: .currency, text: currency)]) + [FieldText(field: .gross, text: entry.text)]
        return store.attempt { try store.core.edit(receipt: id, values: values) }
    }

    private func save() {
        Keyboard.close()
        let name = store.choices.categories.first { $0.id == purpose.category }?.name ?? ""
        var values = [
            FieldText(field: .what, text: purpose.what.isBlank && job == .new ? name : purpose.what),
            FieldText(field: .date, text: (purpose.day ?? .now).isoDay),
            FieldText(field: .category, text: purpose.category),
        ]
        if purpose.hasGuests { values.append(FieldText(field: .guests, text: purpose.guests)) }
        if let id = job.receipt {
            guard store.attempt({ try store.core.edit(receipt: id, values: values) }) else { return }
        } else {
            guard store.add([FieldText(field: .currency, text: currency), FieldText(field: .gross, text: entry.text)] + values) else { return }
        }
        asksPurpose = false
        withAnimation(.snappy) {
            done = Done(amount: "\(entry.shown) \(currencySign(currency))", category: purpose.category, lacksGuests: purpose.hasGuests && purpose.guests.isBlank)
        }
    }

    private func goOn() {
        if let next {
            withAnimation(.snappy) {
                (job, done) = (.fill(next), nil)
                load()
            }
        } else if job == .new {
            withAnimation(.snappy) {
                (entry, currency, done) = (AmountEntry(), "EUR", nil)
                purpose = Purpose(day: .now)
            }
        } else {
            navigator.show([])
            dismiss()
        }
    }

    private func leave() {
        // what is there so far can be seen on its page
        if case .fill(let id) = job { navigator.show([.receipt(id)]) }
        dismiss()
    }
}

/// What an amount was for.
private struct Purpose {
    var category = ""
    var what = ""
    var guests = ""
    var day: Date?

    /// A meal with guests needs their names more than a name of its own.
    var hasGuests: Bool { category == "bewirtung" }
}

private struct Done: Equatable {
    let amount: String
    let category: String
    let lacksGuests: Bool
}

/// "18,50 € wofür?": a category, a few words, the day.
private struct PurposeSheet: View {
    @Environment(Store.self) private var store
    @Environment(\.dynamicTypeSize) private var size
    let amount: String
    let isNew: Bool
    @Binding var purpose: Purpose
    let save: () -> Void
    @State private var picksDay = false
    @FocusState private var isWriting: Bool

    private var isReady: Bool { purpose.day != nil && !(isNew && purpose.category.isEmpty && purpose.what.isBlank) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("\(amount) wofür?")
                .font(.figure(27, relativeTo: .title))
                .lineLimit(1)
                .minimumScaleFactor(0.5)
                .padding(.horizontal, Metrics.margin)
                .padding(.top, 30)
                .accessibilityAddTraits(.isHeader)
            ScrollView {
                CategoryGrid(choices: store.choices.categories, current: purpose.category) { purpose.category = $0 }
            }
            .scrollBounceBehavior(.basedOnSize)
            .contentMargins(.horizontal, 12, for: .scrollContent)
            .contentMargins(.vertical, 18, for: .scrollContent)
            VStack(spacing: 10) {
                HStack(spacing: 10) {
                    words
                    dayButton
                }
                Button("Eintragen", action: save).buttonStyle(.big).disabled(!isReady)
            }
            .padding(.horizontal, Metrics.edge)
            .padding(.bottom, 10)
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
        }
        .foregroundStyle(.ink)
        .calmSheet(size.isAccessibilitySize ? [.large] : [.height(570), .large])
        .presentationDragIndicator(.visible)
        .sheet(isPresented: $picksDay) { DateStep(day: purpose.day, latest: .now) { purpose.day = $0; return true } }
    }

    private var words: some View {
        let prompt = purpose.hasGuests ? "Wer war dabei?" : "Was war es?"
        return TextField(prompt, text: purpose.hasGuests ? $purpose.guests : $purpose.what, prompt: Text(prompt).foregroundStyle(Color.muted))
            .fontWeight(.medium)
            .focused($isWriting)
            .submitLabel(.done)
            .padding(.horizontal, 18)
            .frame(minHeight: 58)
            .background(Color.tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
            .contentShape(.rect)
            .onTapGesture { isWriting = true }
    }

    private var dayButton: some View {
        let text = purpose.day.map { day in
            if Calendar.current.isDateInToday(day) { return "Heute" }
            if Calendar.current.isDateInYesterday(day) { return "Gestern" }
            return day.formatted(.dateTime.day().month(.abbreviated).locale(Locale(identifier: "de_DE")))
        }
        return Button {
            Keyboard.close()
            picksDay = true
        } label: {
            Text(text ?? "Wann?")
                .fontWeight(.semibold)
                .foregroundStyle(text == nil ? Color.actionText : .ink)
                .lineLimit(1)
                .fixedSize()
                .padding(.horizontal, 16)
                .frame(minHeight: 58)
                .background(text == nil ? Color.soft : .tile, in: .rect(cornerRadius: Metrics.field, style: .continuous))
        }
        .buttonStyle(.pressed)
        .accessibilityLabel("Datum")
        .accessibilityValue(text ?? "")
    }
}

/// The coin falls in, and that is that.
private struct DonePage: View {
    @Environment(\.accessibilityReduceMotion) private var isCalm
    let done: Done
    let button: String
    let action: () -> Void
    @State private var hasLanded = false

    var body: some View {
        let isUp = !hasLanded && !isCalm
        VStack(spacing: 0) {
            VStack(spacing: 0) {
                Coin(glyph: .category(done.category), size: 128, ground: .action)
                    .rotationEffect(.degrees(isUp ? -50 : 0))
                    .offset(y: isUp ? -560 : 0)
                    .padding(.bottom, 28)
                Text(done.amount).font(.figure(66)).tracking(-2).lineLimit(1).minimumScaleFactor(0.5)
                Text(done.lacksGuests ? "Eingetragen. Wer dabei war, kannst du später ergänzen." : "Eingetragen")
                    .font(.text(.title3, .medium))
                    .multilineTextAlignment(.center)
                    .padding(.top, 4)
            }
            .frame(maxHeight: .infinity)
            .accessibilityElement(children: .combine)
            Button(button, action: action).buttonStyle(.big(.onAction))
        }
        .padding(.horizontal, Metrics.edge)
        .padding(.bottom, 12)
        .onAppear { withAnimation(.spring(duration: 0.55, bounce: 0.3)) { hasLanded = true } }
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
