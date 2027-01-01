import GroschenCore
import SwiftUI
import UniformTypeIdentifiers

/// What is being added right now, and to what.
@Observable
final class Capture {
    /// A receipt that gets more; nil = a new one.
    private(set) var receipt: String?
    var scans = false
    var picks = false
    var typesByHand = false
    let dictation = Dictation()

    func start(_ kind: CaptureKind, for receipt: String? = nil) {
        self.receipt = receipt
        switch kind {
        case .photo: scans = true
        case .file: picks = true
        case .dictation: Task { await dictation.start() }
        case .byHand: typesByHand = true
        }
    }
}

/// Everything that a new receipt can come from, over whatever page is open.
struct CaptureHost: ViewModifier {
    @Environment(Store.self) private var store
    @Environment(Navigator.self) private var navigator
    @Bindable var capture: Capture

    func body(content: Content) -> some View {
        content
            .fullScreenCover(isPresented: $capture.scans) {
                ScanScreen(receipt: capture.receipt) { takeIn($0) }.calmMotion()
            }
            .fileImporter(isPresented: $capture.picks, allowedContentTypes: [.pdf, .image, .xml], allowsMultipleSelection: true) { result in
                store.attempt { try handIn(result.get()) }
            }
            .sheet(isPresented: $capture.typesByHand) {
                ByHandSheet { id in navigator.path = [.receipt(id)] }
            }
    }

    private func handIn(_ urls: [URL]) throws {
        guard !urls.isEmpty else { return }
        let place = try store.inbox.prepare()
        var entry = InboxEntry(id: store.core.newId(), created: Int64(Date.now.timeIntervalSince1970), receipt: capture.receipt)
        for (i, url) in urls.enumerated() {
            let isOutside = url.startAccessingSecurityScopedResource()
            defer { if isOutside { url.stopAccessingSecurityScopedResource() } }
            let path = "\(i)-original.\(url.pathExtension.isEmpty ? "bin" : url.pathExtension)"
            try FileManager.default.copyItem(at: url, to: place.appending(path: path))
            entry.files.append(.init(name: url.lastPathComponent, path: path))
        }
        try store.inbox.hand(in: place, entry)
        takeIn(entry.id)
    }

    /// Without an AI a new receipt opens by itself: somebody has to enter what it says.
    private func takeIn(_ id: String) {
        guard capture.receipt == nil, !store.home.ai else { return store.takeIn() }
        let before = navigator.path
        Task {
            await store.importer.run(store)
            // whoever has gone on to another page meanwhile stays there
            if navigator.path == before, store.receipt(id)?.toFill == true { navigator.path = [.receipt(id)] }
        }
    }
}

/// An expense without a receipt: what, how much, when.
private struct ByHandSheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @Environment(\.dynamicTypeSize) private var size
    let open: (String) -> Void
    @State private var what = ""
    @State private var amount = ""
    @State private var day = Date.now
    @FocusState private var focus: Int?

    var body: some View {
        NavigationStack {
            VStack(alignment: .leading, spacing: 0) {
                TextField("Was war es?", text: $what, axis: .vertical)
                    .font(.title3.weight(.medium))
                    .lineLimit(1...3)
                    .focused($focus, equals: 0)
                    .submitLabel(.next)
                    .onChange(of: what) { _, now in
                        // in a field that grows, return would make a new line
                        guard now.contains("\n") else { return }
                        what = now.replacing("\n", with: " ").trimmingCharacters(in: .whitespaces)
                        focus = 1
                    }
                    .padding(.vertical, 14)
                Hairline()
                TextField("0,00 €", text: $amount)
                    .font(.largeTitle.weight(.semibold))
                    .monospacedDigit()
                    .keyboardType(.decimalPad)
                    .focused($focus, equals: 1)
                    .padding(.vertical, 12)
                Hairline()
                // large type leaves no room for the word beside the date, and a date explains itself
                let date = DatePicker("Datum", selection: $day, in: ...Date.now, displayedComponents: .date)
                Group { if size.isAccessibilitySize { date.labelsHidden() } else { date } }
                    .padding(.vertical, 12)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, Metrics.margin)
            .padding(.top, 4)
            .navigationTitle("Ohne Beleg")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Abbrechen", systemImage: "xmark", role: .cancel) { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Anlegen", systemImage: "checkmark", action: add).disabled(what.isBlank || amount.isBlank)
                }
            }
        }
        .calmSheet([.height(320), .large])
        .onAppear { focus = 0 }
    }

    private func add() {
        if let id = store.add(what: what, amount: amount, day: day) {
            dismiss()
            open(id)
        }
    }
}
