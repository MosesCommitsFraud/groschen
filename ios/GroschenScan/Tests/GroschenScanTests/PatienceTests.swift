import Foundation
import Testing
@testable import GroschenScan

@Suite struct PatienceTests {
    /// Like Vision at its worst: no answer, and deaf to being cancelled.
    private func never() async -> Int {
        await withUnsafeContinuation { (_: UnsafeContinuation<Int, Never>) in }
    }

    @Test func anAnswerIsPassedOn() async {
        #expect(await Patience(limit: 5).wait { 7 } == 7)
    }

    @Test(.timeLimit(.minutes(1))) func whatNeverAnswersIsGivenUp() async {
        let patience = Patience(limit: 0.3, pause: 60)
        let start = Date.now
        #expect(await patience.wait { await never() } == nil)
        // the other pages do not wait again
        for _ in 0..<40 { #expect(await patience.wait { await never() } == nil) }
        #expect(Date.now.timeIntervalSince(start) < 10)
    }

    @Test(.timeLimit(.minutes(1))) func laterItGetsAnotherChance() async throws {
        let patience = Patience(limit: 0.2, pause: 0.2)
        #expect(await patience.wait { await never() } == nil)
        try await Task.sleep(for: .seconds(0.5))
        #expect(await patience.wait { 7 } == 7)
    }

    @Test(.timeLimit(.minutes(1))) func aPageIsReadWithoutTextThen() async throws {
        let page = await TextReader.read(try paper("taxi"), patience: Patience(limit: 0))
        #expect(page.text.isEmpty && page.codes.isEmpty && page.hasFailed)
    }
}
