import Foundation
import GroschenCore
import Testing
@testable import Groschen

private nonisolated let code = ProcessInfo.processInfo.environment["GROSCHEN_CODE"] ?? ""
private nonisolated let second = ProcessInfo.processInfo.environment["GROSCHEN_SECOND_CODE"] ?? ""

/// Against a real server. Only runs with a code for a first device from `groschen-server new-person`, given to
/// xcodebuild as TEST_RUNNER_GROSCHEN_CODE, and one for another person as TEST_RUNNER_GROSCHEN_SECOND_CODE.
@Suite(.serialized, .enabled(if: !code.isEmpty)) struct ServerTests {
    private nonisolated final class Memory: Secrets, @unchecked Sendable {
        private let lock = NSLock()
        private var values: [String: Data] = [:]

        func read(name: String) -> Data? { lock.withLock { values[name] } }
        func write(name: String, value: Data?) -> Bool {
            lock.withLock { values[name] = value }
            return true
        }
    }

    private func device() throws -> Core {
        let folder = URL.temporaryDirectory.appending(path: "Server-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        return try Core.open(folder: folder.path(percentEncoded: false), device: "Test", observer: Changes(), secrets: Memory())
    }

    private func until(_ what: String, _ isTrue: () -> Bool) async throws {
        for _ in 0..<150 {
            if isTrue() { return }
            try await Task.sleep(for: .milliseconds(200))
        }
        Issue.record("Took too long: \(what)")
    }

    @Test func whatOneDeviceChangesTheOtherShows() async throws {
        let phone = try device()
        try await phone.join(code: code, name: "")
        try await until("ready") { phone.home().standing == .ready }

        let id = phone.newId()
        let values = [FieldText(field: .what, text: "Parkuhr"), FieldText(field: .gross, text: "4,50"), FieldText(field: .date, text: "2027-01-01")]
        try phone.add(id: id, created: Int64(Date.now.timeIntervalSince1970), files: [], spoken: "", values: values)
        #expect(phone.home().unsent == 1)
        try await until("sent") { phone.home().unsent == 0 }

        let other = try device()
        try await other.join(code: try await phone.newCode().link, name: "")
        try await until("there") { other.receipt(id: id) != nil }
        #expect(other.receipt(id: id)?.amount == "4,50\u{a0}€")

        try phone.edit(receipt: id, values: [FieldText(field: .gross, text: "5"), FieldText(field: .occasion, text: "Messe")])
        try await until("changed") { other.receipt(id: id)?.amount == "5,00\u{a0}€" }
        #expect(other.receipt(id: id)?.field(.occasion).text == "Messe")
        #expect(try await other.history(id: id).contains { $0.what == "Betrag" || $0.new.contains("5,00") })

        var trip = phone.newTrip()
        trip.title = "Werksbesuch"
        try phone.putTrip(draft: trip)
        try await until("trip") { other.trips().contains { $0.title == "Werksbesuch" } }
        try other.delete(receipt: id)
        try await until("deleted") { phone.receipt(id: id) == nil }

        #expect(try await phone.devices().count == 2)
        try await other.leave()
        #expect(other.home().standing == .new && other.trips().isEmpty)
        try await until("left") { phone.home().standing == .ready }
        #expect(try await phone.devices().count == 1)
    }

    /// From an iPhone without a server to one that gives everything back. The other test has used up the code, so this
    /// one needs its own.
    @Test(.enabled(if: !second.isEmpty)) func startsAloneAndComesBackWithTheKey() async throws {
        let phone = try device()
        #expect(phone.home().alone)
        let id = phone.newId()
        try phone.add(id: id, created: Int64(Date.now.timeIntervalSince1970), files: [], spoken: "", values: [FieldText(field: .what, text: "Parkuhr"), FieldText(field: .gross, text: "4,50"), FieldText(field: .date, text: "2027-01-01")])
        let flowers = try phone.addCategory(name: "Blumen", icon: "flower")
        try phone.edit(receipt: id, values: [FieldText(field: .category, text: flowers)])

        // what was entered alone arrives
        try await phone.join(code: second, name: "")
        try await until("sent") { phone.home().standing == .ready && phone.home().unsent == 0 }
        #expect(!phone.home().alone)
        #expect(try await phone.account().own.receipts == 1)
        #expect(phone.categories().contains { $0.name == "Blumen" && $0.icon == "flower" })
        #expect(try await !phone.ai().there)

        // every device is gone, the key is left
        let key = try await phone.newRecoveryKey()
        #expect(phone.recoveryKey() == key)
        #expect(try await phone.account().recovery != nil)
        try await phone.leave()
        #expect(phone.home().alone && phone.receipt(id: id) == nil)
        let new = try device()
        try await new.join(code: key, name: "")
        try await until("back") { new.receipt(id: id) != nil }
        #expect(new.calendar(day: "2027-01-01")?.categories.first?.name == "Blumen")

        try await new.deleteAll()
        #expect(new.home().alone && new.receipt(id: id) == nil)
        await #expect(throws: (any Error).self) { try await device().join(code: key, name: "") }
    }
}
