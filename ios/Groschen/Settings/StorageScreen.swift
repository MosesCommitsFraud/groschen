import GroschenCore
import SwiftUI

/// How much there is, at the server and on this iPhone. Only to look at: what may go is for an admin to decide.
struct StorageScreen: View {
    @Environment(Store.self) private var store
    @State private var account: AccountInfo?
    @State private var room: Room?
    @State private var problem: String?

    private var isAlone: Bool { store.home.alone && !store.home.demo }

    var body: some View {
        SettingsPage(title: "Speicher") {
            if !isAlone {
                if let account {
                    VStack(alignment: .leading, spacing: 0) {
                        Text("\(account.own.receipts)")
                            .font(.figure(60))
                            .tracking(-2)
                            .contentTransition(.numericText())
                        Text(account.own.receipts == 1 ? "Beleg auf dem Server" : "Belege auf dem Server").foregroundStyle(.muted)
                    }
                    .foregroundStyle(.ink)
                    .padding(.horizontal, Metrics.margin - Metrics.edge)
                    .padding(.bottom, 10)
                    .accessibilityElement(children: .combine)
                    StoredRows(stored: account.own)
                    if let all = account.all {
                        SectionHead(text: "Ganze Firma")
                        ValueRow(label: "Belege", text: "\(all.receipts)", action: nil)
                        StoredRows(stored: all)
                    }
                } else if let problem {
                    Note(text: problem)
                } else {
                    TurningCoin(size: 48).frame(maxWidth: .infinity).padding(.vertical, 40)
                }
            }
            if let room {
                SectionHead(text: "Auf diesem iPhone")
                ValueRow(label: "Belege", text: "\(room.all.receipts)", action: nil)
                StoredRows(stored: room.all)
            }
        }
        .task(id: store.revision) {
            room = await store.room()
            await load()
        }
    }

    private func load() async {
        guard !isAlone else { return }
        do {
            account = try await store.core.account()
            problem = nil
        } catch {
            if account == nil { problem = message(of: error) }
        }
    }
}

private struct StoredRows: View {
    let stored: Stored

    var body: some View {
        ValueRow(label: "Dateien", text: "\(stored.files)", action: nil)
        ValueRow(label: "Platz", text: stored.size, action: nil)
    }
}
