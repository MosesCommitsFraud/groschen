import GroschenCore
import SwiftUI

struct ReceiptScreen: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(Store.self) private var store
    @Environment(Capture.self) private var capture
    let id: String
    @State private var shown: ShownPage?
    @State private var showsHistory = Launch.opens("history")
    @State private var step = ReceiptStep.atLaunch
    @Namespace private var pages

    var body: some View {
        if let receipt = store.receipt(id) {
            GeometryReader { page in
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        ReceiptHead(receipt: receipt, bar: page.safeAreaInsets.top) { step = $0 }
                        PagesStrip(files: receipt.files, namespace: pages) { shown = $0 }
                        ReceiptTiles(receipt: receipt) { step = $0 }
                            .padding(.horizontal, Metrics.edge)
                            .padding(.top, 14)
                    }
                    .padding(.bottom, 24)
                }
                .scrollDismissesKeyboard(.interactively)
                .defaultScrollAnchor(Launch.opens("end") ? .bottom : nil)
                .reachesUp(receipt.coin.head, bar: receipt.coin.bar)
            }
            .background(Color.paper.ignoresSafeArea())
            .navigationTitle("Beleg")
            .toolbarTitleDisplayMode(.inline)
            .toolbar {
                if !receipt.closed {
                    ToolbarItem(placement: .topBarTrailing) {
                        // more for this receipt: another page, a file, or something said
                        Menu("Ergänzen", glyph: .plus) {
                            ForEach([CaptureKind.photo, .file, .dictation]) { kind in
                                Button(kind.label, glyph: kind.glyph) { capture.start(kind, for: id) }
                            }
                        }
                    }
                }
                ToolbarItem(placement: .topBarTrailing) {
                    Menu("Mehr", glyph: .more) {
                        ShareOriginals(files: receipt.files)
                        Button("Verlauf", glyph: .history) { showsHistory = true }
                        if !receipt.closed {
                            if store.home.ai && receipt.status != .reading && !(receipt.files.isEmpty && receipt.spoken.isEmpty) {
                                Button("Neu lesen", glyph: .again) { store.attempt { try store.core.readAgain(receipt: id) } }
                            }
                            Divider()
                            Button("Löschen", glyph: .trash, role: .destructive) {
                                if store.delete(id) { dismiss() }
                            }
                        }
                    }
                }
            }
            .safeAreaBar(edge: .bottom) {
                if capture.dictation.isActive { DictationBar(dictation: capture.dictation) }
            }
            .fullScreenCover(item: $shown) { page in
                PageViewer(pages: receipt.files.flatMap(\.pictures), start: page.id)
                    .navigationTransition(.zoom(sourceID: page.id, in: pages))
            }
            .onAppear { if Launch.opens("pages") { shown = receipt.files.flatMap(\.pictures).first.map(ShownPage.init) } }
            .sheet(isPresented: $showsHistory) { HistorySheet(id: id) }
            .sheet(item: $step) { ReceiptStepSheet(receipt: receipt, step: $0) }
        } else {
            NothingHere(text: "Diesen Beleg gibt es nicht mehr.", glyph: .paper)
        }
    }
}

struct ShownPage: Identifiable {
    /// The file of the picture.
    let id: String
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
                HStack(spacing: 10) {
                    ForEach(pictures, id: \.self) { id in
                        Button { open(ShownPage(id: id)) } label: {
                            PageImage(id: id, pixels: 1200)
                                .frame(minWidth: 70)
                                .clipShape(.rect(cornerRadius: Metrics.picture, style: .continuous))
                                .matchedTransitionSource(id: id, in: namespace)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel("Seite \((pictures.firstIndex(of: id) ?? 0) + 1) von \(pictures.count)")
                    }
                }
                .frame(height: 168)
                .padding(14)
                .containerRelativeFrame(.horizontal) { max($0, $1 == .horizontal ? $0 - 2 * Metrics.edge : 0) }
            }
            .scrollIndicators(.hidden)
            .background(Color.tile, in: .rect(cornerRadius: Metrics.key, style: .continuous))
            .clipShape(.rect(cornerRadius: Metrics.key, style: .continuous))
            .padding(.horizontal, Metrics.edge)
            .padding(.top, 14)
        }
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
            ShareLink(items: here) { SharePreview($0.name) } label: { Label("Original teilen", glyph: .share) }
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
                ToolbarItem(placement: .cancellationAction) { Button("Schließen", glyph: .close, role: .cancel) { dismiss() } }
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
