import Testing
@testable import Groschen

@Suite struct QuestionTests {
    private func question(_ key: String, _ text: String) -> Questions.Question { .init(key: key, title: "Abendessen", text: text) }

    @Test func eachQuestionIsToldOnce() {
        let (a, b) = (question("beleg/1", "Wer war dabei?"), question("reise/2", "Mit dem Auto?"))
        #expect(Questions.compare([a, b], told: []).new == [a, b])
        #expect(Questions.compare([a, b], told: [a.mark]).new == [b])
        #expect(Questions.compare([a, b], told: [a.mark, b.mark]).new.isEmpty)
    }

    @Test func otherWordsAreANewQuestion() {
        let (old, new) = (question("beleg/1", "Wer war dabei?"), question("beleg/1", "Und welcher Kunde?"))
        let change = Questions.compare([new], told: [old.mark])
        #expect(change.new == [new])
        #expect(change.over == ["beleg/1"])
    }

    @Test func whatIsAnsweredGoesAway() {
        #expect(Questions.compare([], told: [question("reise/2", "Mit dem Auto?").mark]).over == ["reise/2"])
    }

    @Test func aNotificationLeadsToItsPage() {
        #expect(Questions.route("beleg/1") == .receipt("1"))
        #expect(Questions.route("reise/2") == .trip("2"))
        #expect(Questions.route("unsinn") == nil)
    }
}
