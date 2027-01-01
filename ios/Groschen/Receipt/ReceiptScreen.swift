import GroschenCore
import SwiftUI

struct ReceiptScreen: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    let id: String
    @State private var shown: ShownPage?
    @State private var showsHistory = Launch.opens("history")
    /// Whether it is being filled in from the picture; decided when it is opened, so nothing jumps with the last value.
    @State private var fills: Bool?
    @State private var isTyping = false
    @Namespace private var pages

    var body: some View {
        if let receipt = store.receipt(id) {
            let fills = fills ?? receipt.isForHand, pictures = receipt.files.flatMap(\.pictures)
            VStack(spacing: 0) {
                // half of what the keyboard leaves
                if fills, !pictures.isEmpty { PagesPane(pages: pictures).frame(maxHeight: .infinity) }
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if !fills { PagesStrip(files: receipt.files, namespace: pages) { shown = $0 } }
                        ReceiptHead(receipt: receipt, fills: fills)
                        ReceiptNotes(receipt: receipt)
                        ReceiptForm(receipt: receipt)
                    }
                    .padding(.bottom, 24)
                }
                .scrollDismissesKeyboard(.interactively)
                .defaultScrollAnchor(Launch.opens("end") ? .bottom : nil)
                .frame(maxHeight: .infinity)
            }
            .onAppear { self.fills = self.fills ?? receipt.isForHand }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in isTyping = true }
            .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in isTyping = false }
            .navigationTitle("Beleg")
            .navigationSubtitle(receipt.statusLabel)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if !receipt.closed {
                    ToolbarItem(placement: .topBarTrailing) {
                        // more for this receipt: another page, a file, or something said
                        Menu("Ergänzen", systemImage: "plus") {
                            ForEach([CaptureKind.photo, .file, .dictation]) { kind in
                                Button(kind.label, systemImage: kind.icon) { capture.start(kind, for: id) }
                            }
                        }
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Menu("Mehr", systemImage: "ellipsis") {
                        ShareOriginals(files: receipt.files)
                        Button("Verlauf", systemImage: "clock") { showsHistory = true }
                        if !receipt.closed {
                            if store.home.ai && receipt.status != .reading && !(receipt.files.isEmpty && receipt.spoken.isEmpty) {
                                Button("Neu lesen", systemImage: "arrow.clockwise") { store.attempt { try store.core.readAgain(receipt: id) } }
                            }
                            Divider()
                            Button("Löschen", systemImage: "trash", role: .destructive) {
                                if store.delete(id) { dismiss() }
                            }
                        }
                    }
                }
            }
            .safeAreaBar(edge: .bottom) {
                if capture.dictation.isActive {
                    DictationBar(dictation: capture.dictation)
                } else if fills, !isTyping, !receipt.lacksValues {
                    FillNext(id: id)
                }
            }
            .fullScreenCover(item: $shown) { page in
                PageViewer(pages: receipt.files.flatMap(\.pictures), start: page.id)
                    .navigationTransition(.zoom(sourceID: page.id, in: pages))
            }
            .onAppear { if Launch.opens("pages") { shown = receipt.files.flatMap(\.pictures).first.map(ShownPage.init) } }
            .sheet(isPresented: $showsHistory) { HistorySheet(id: id) }
        } else {
            ContentUnavailableView("Diesen Beleg gibt es nicht mehr.", systemImage: "doc")
        }
    }
}

struct ShownPage: Identifiable {
    /// The file of the picture.
    let id: String
}

/// Filled in: on to the next one, or back to the list after the last.
private struct FillNext: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @Environment(Navigator.self) private var navigator
    let id: String

    var body: some View {
        let next = store.home.toFill.first { $0 != id }
        Button {
            guard let next else { return dismiss() }
            navigator.path = navigator.path.dropLast() + [.receipt(next)]
        } label: {
            Text(next == nil ? "Fertig" : "Nächster Beleg").fontWeight(.semibold).frame(maxWidth: .infinity).padding(.vertical, 6)
        }
        .buttonStyle(.glassProminent)
        .foregroundStyle(.onAccent)
        .padding(.horizontal, Metrics.margin)
        .padding(.vertical, 8)
    }
}

/// The pictures side by side. A till receipt is narrow, so several can be seen at once.
private struct PagesStrip: View {
    let files: [FileInfo]
    let namespace: Namespace.ID
    let open: (ShownPage) -> Void

    var body: some View {
        let pictures = files.flatMap(\.pictures)
        if !pictures.isEmpty {
            ScrollView(.horizontal) {
                HStack(spacing: 12) {
                    ForEach(pictures, id: \.self) { id in
                        Button { open(ShownPage(id: id)) } label: {
                            PageImage(id: id, pixels: 1200)
                                .frame(minWidth: 90)
                                .clipShape(.rect(cornerRadius: 6))
                                .matchedTransitionSource(id: id, in: namespace)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Seite \((pictures.firstIndex(of: id) ?? 0) + 1) von \(pictures.count)")
                    }
                }
                .frame(height: 250)
                .padding(.top, 8)
                .padding(.horizontal, Metrics.margin)
                .containerRelativeFrame(.horizontal) { max($0, $1 == .horizontal ? $0 : 0) }
            }
            .scrollIndicators(.hidden)
        }
    }
}

/// What it was and how much: the two things everybody looks for.
private struct ReceiptHead: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo
    /// The amount first, as it is what one looks for on the picture, then what it was.
    let fills: Bool
    @State private var next: Field?

    var body: some View {
        let what = receipt.field(.what), gross = receipt.field(.gross)
        VStack(alignment: .leading, spacing: 6) {
            InlineText(value: what.raw, prompt: receipt.status == .reading ? "Wird gelesen" : "Was war es?", isEditable: !receipt.closed, isNext: next == .what) { text in
                store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: .what, text: text)]) }
            }
            .accessibilityLabel(what.label)
            .font(.title3.weight(.medium))
            .foregroundStyle(receipt.closed ? AnyShapeStyle(.primary) : AnyShapeStyle(.tint))
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                InlineAmount(text: gross.text, raw: gross.raw, isEditable: !receipt.closed, isNext: next == .gross, goOn: fills && what.raw.isEmpty ? { next = .what } : nil) { text in
                    store.attempt { try store.core.edit(receipt: receipt.id, values: [FieldText(field: .gross, text: text)]) }
                }
                .accessibilityLabel(gross.label)
                .font(.largeTitle.weight(.semibold))
                if receipt.foreign, !receipt.field(.euro).text.isEmpty {
                    Text(receipt.field(.euro).text).font(.title3).foregroundStyle(.secondary).monospacedDigit()
                }
            }
            .foregroundStyle(receipt.closed ? AnyShapeStyle(.primary) : AnyShapeStyle(.tint))
            Doubt(receipt: receipt, field: gross)
            Doubt(receipt: receipt, field: what)
        }
        .padding(.horizontal, Metrics.margin)
        .padding(.top, fills ? 16 : 22)
        .padding(.bottom, 16)
        .task {
            // a keyboard that comes while the page is still moving in makes the scroll views lay each other out for ever
            guard receipt.toFill, gross.raw.isEmpty, (try? await Task.sleep(for: .milliseconds(650))) != nil, next == nil else { return }
            next = .gross
        }
    }
}

/// What the admin asks, what is odd, and why it is not read yet.
private struct ReceiptNotes: View {
    @Environment(Store.self) private var store
    let receipt: ReceiptInfo

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if receipt.status == .question {
                QuestionNote(question: receipt.question) { text in store.attempt { try store.core.answer(receipt: receipt.id, text: text) } }
            } else if !receipt.answer.isEmpty {
                NoteText(text: receipt.question, detail: receipt.answer)
            }
            if receipt.status == .reading, !receipt.problem.isEmpty {
                NoteText(text: receipt.problem, detail: nil)
            }
            ForEach(receipt.hints, id: \.text) { hint in
                Label {
                    Text(hint.text)
                } icon: {
                    Image(systemName: hint.warning ? "exclamationmark.circle" : "checkmark.circle")
                }
                .foregroundStyle(hint.warning ? AnyShapeStyle(.attention) : AnyShapeStyle(.secondary))
            }
        }
        .font(.subheadline)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, Metrics.margin)
        .padding(.bottom, 10)
    }
}

struct NoteText: View {
    let text: String
    let detail: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(text).fontWeight(.medium)
            if let detail { Text(detail).foregroundStyle(.secondary) }
        }
        .padding(14)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.fill, in: .rect(cornerRadius: 16))
    }
}

struct QuestionNote: View {
    let question: String
    let reply: (String) -> Void
    @State private var answer = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(question).font(.body.weight(.medium))
            HStack(alignment: .bottom, spacing: 10) {
                TextField("Antwort", text: $answer, axis: .vertical)
                    .font(.body)
                    .lineLimit(1...6)
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .background(Color(uiColor: .systemBackground), in: .rect(cornerRadius: 20))
                Button("Antworten", systemImage: "arrow.up") {
                    Keyboard.close()
                    reply(answer)
                }
                .labelStyle(.iconOnly)
                .fontWeight(.semibold)
                .foregroundStyle(.onAccent)
                .dynamicTypeSize(...DynamicTypeSize.xxLarge) // the circle does not grow with it
                .frame(width: 42, height: 42)
                .background(.tint, in: .circle)
                .opacity(answer.isBlank ? 0.35 : 1)
                .disabled(answer.isBlank)
            }
        }
        .padding(14)
        .background(Color.fill, in: .rect(cornerRadius: 20))
    }
}

/// Hands the originals to other apps, as they came.
private struct ShareOriginals: View {
    @Environment(Store.self) private var store
    let files: [FileInfo]

    var body: some View {
        // only what is on this iPhone can be handed over at once
        let here = files.compactMap { file in store.core.fileHere(id: file.id).map { SharedFile(name: file.name, url: URL(filePath: $0)) } }
        if !here.isEmpty {
            ShareLink(items: here) { SharePreview($0.name) } label: { Label("Original teilen", systemImage: "square.and.arrow.up") }
        }
    }
}

/// On disk a file is called like its checksum; others get it with its name.
private nonisolated struct SharedFile: Transferable {
    let name: String
    let url: URL

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(exportedContentType: .data) { file in
            let folder = URL.temporaryDirectory.appending(path: "Teilen/\(file.url.lastPathComponent.prefix(12))")
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            let copy = folder.appending(path: file.name.replacing("/", with: "-"))
            if !FileManager.default.fileExists(atPath: copy.path(percentEncoded: false)) { try FileManager.default.copyItem(at: file.url, to: copy) }
            return SentTransferredFile(copy)
        }
    }
}

private struct HistorySheet: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    let id: String
    @State private var lines: [HistoryLine]?
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            List(Array((lines ?? []).enumerated()), id: \.offset) { _, line in
                VStack(alignment: .leading, spacing: 3) {
                    Text("\(line.what): \(line.new.isEmpty ? "entfernt" : line.new)")
                    Text([line.who, Date(timeIntervalSince1970: TimeInterval(line.at)).formatted(.dateTime.day().month().hour().minute())].joined(separator: ", "))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                .listRowBackground(Color.clear)
            }
            .listStyle(.plain)
            .overlay {
                if let problem {
                    Text(problem).foregroundStyle(.secondary).multilineTextAlignment(.center).padding(40)
                } else if lines == nil {
                    ProgressView()
                }
            }
            .navigationTitle("Verlauf")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", systemImage: "xmark", role: .cancel) { dismiss() } }
            }
        }
        .calmSheet([.medium, .large])
        .task {
            do { lines = try await store.core.history(id: id) } catch { problem = message(of: error) }
        }
    }
}

extension ReceiptInfo {
    var lacksValues: Bool { field(.gross).raw.isEmpty || field(.date).raw.isEmpty }
    /// Nobody reads it, or not now.
    var isForHand: Bool { toFill || status == .reading && !problem.isEmpty && lacksValues }

    /// The core sends all of them, whether known or not.
    func field(_ f: Field) -> FieldInfo {
        fields.first { $0.field == f } ?? FieldInfo(field: f, label: "", text: "", raw: "", doubt: "", source: nil)
    }
}

extension String {
    var isBlank: Bool { allSatisfy(\.isWhitespace) }
}
