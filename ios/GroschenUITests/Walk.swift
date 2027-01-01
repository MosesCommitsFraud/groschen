import UIKit
import XCTest

/// Somebody with a finger who knows only what is on the screen. Leaves a picture of every
/// step in the folder PICTURES, if there is one.
@MainActor
class Walk: XCTestCase {
    let app = XCUIApplication()
    private let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
    private var shots = 0
    private static let folder = ProcessInfo.processInfo.environment["PICTURES"].map { URL(filePath: $0) }

    override func setUp() async throws {
        // a mistake on one page says nothing about the next
        continueAfterFailure = true
        XCUIDevice.shared.orientation = .portrait
    }

    override func tearDown() async throws {
        if let run = testRun, run.failureCount > 0 { note("tree-\(title).txt", app.debugDescription) }
    }

    /// The app as it is after installing it, in German.
    func launch(_ arguments: [String] = [], largest: Bool = false) {
        app.launchArguments = ["-AppleLanguages", "(de)", "-AppleLocale", "de_DE"] + arguments
        if largest { app.launchArguments += ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"] }
        app.launch()
    }

    /// It starts where an amount is entered; most of the tests begin with the receipts.
    func startPreview(_ arguments: [String] = [], largest: Bool = false, at page: String = "Belege") {
        launch(arguments, largest: largest)
        tap(app.buttons["Ansehen ohne Server"])
        XCTAssert(app.buttons["Scannen"].waitForExistence(timeout: 20), "the page for the amount is not there")
        if page != "Eintragen" { open(page) }
    }

    /// One of the three in the bar.
    func open(_ page: String) { tap(app.tabBars.buttons[page]) }

    // ---- finding

    /// The first thing that is called like this, whatever it is.
    func thing(_ text: String) -> XCUIElement { app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", text)).firstMatch }
    func thing(from start: String) -> XCUIElement { app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", start)).firstMatch }
    func thing(with part: String) -> XCUIElement { app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", part)).firstMatch }

    /// A field to type into, by its name or by what stands in it while it is empty.
    func field(_ name: String) -> XCUIElement {
        let types = [XCUIElement.ElementType.textField, .textView, .searchField].map { $0.rawValue }
        return app.descendants(matching: .any).matching(NSPredicate(format: "elementType IN %@ AND (label == %@ OR placeholderValue == %@)", types, name, name)).firstMatch
    }

    func value(_ e: XCUIElement) -> String { e.value as? String ?? "" }

    // ---- touching

    func tap(_ e: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        guard e.waitForExistence(timeout: 10) else { return XCTFail("\(e) is not there", file: file, line: line) }
        guard reach(e, file: file, line: line) else { return }
        e.tap()
    }

    /// Scrolls until it can be touched.
    @discardableResult
    func reach(_ e: XCUIElement, file: StaticString = #filePath, line: UInt = #line) -> Bool {
        for round in 0..<14 {
            if isFree(e, scrolled: round > 0) { return true }
            // a sheet may still be on its way
            RunLoop.current.run(until: .now.addingTimeInterval(0.6))
            if isFree(e, scrolled: round > 0) { return true }
            let isAbove = e.exists && e.frame.midY < app.frame.midY
            // above the keyboard, if there is one
            let low = app.keyboards.firstMatch.exists ? 0.5 : 0.7
            drag(isAbove ? 0.35 : low, isAbove ? 0.65 : low - 0.3)
        }
        XCTFail("\(e) cannot be reached", file: file, line: line)
        snap("nicht-erreichbar")
        return false
    }

    /// Can be touched, and was not scrolled under the bar on top: that one takes the finger, though
    /// what is below it still counts as hittable. Menus and alerts lie above the bar.
    private func isFree(_ e: XCUIElement, scrolled: Bool) -> Bool {
        guard e.exists, e.isHittable else { return false }
        guard scrolled else { return true }
        let bar = app.navigationBars.firstMatch
        guard bar.exists, e.frame.midY < bar.frame.maxY else { return true }
        return app.navigationBars.buttons.matching(NSPredicate(format: "label == %@", e.label)).firstMatch.exists
    }

    /// From one height of the screen to the other, without a swing.
    func drag(_ from: CGFloat, _ to: CGFloat) {
        // at the edge, where nothing is that takes the finger for itself
        let at = { (y: CGFloat) in self.app.coordinate(withNormalizedOffset: CGVector(dx: 0.03, dy: y)) }
        at(from).press(forDuration: 0.02, thenDragTo: at(to), withVelocity: .fast, thenHoldForDuration: 0.1)
    }

    func touch(_ x: CGFloat, _ y: CGFloat) { app.coordinate(withNormalizedOffset: CGVector(dx: x, dy: y)).tap() }

    /// Replaces what stands in a field.
    func type(_ text: String, into e: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        tap(e, file: file, line: line)
        guard app.keyboards.firstMatch.waitForExistence(timeout: 8) else { return XCTFail("no keyboard", file: file, line: line) }
        // behind the last letter
        e.coordinate(withNormalizedOffset: CGVector(dx: 0.98, dy: 0.8)).tap()
        e.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: value(e).count + 2) + text)
    }

    /// Answers a question of the system, if there is one.
    func answerSystem(_ answers: [String], within seconds: TimeInterval = 4) {
        let end = Date.now.addingTimeInterval(seconds)
        while Date.now < end {
            for answer in answers where system.buttons[answer].exists { return system.buttons[answer].tap() }
        }
    }

    // ---- checking

    func wait(_ what: String, for seconds: TimeInterval = 10, file: StaticString = #filePath, line: UInt = #line, _ isSo: () -> Bool) {
        let end = Date.now.addingTimeInterval(seconds)
        while Date.now < end {
            if isSo() { return }
            RunLoop.current.run(until: .now.addingTimeInterval(0.2))
        }
        XCTFail("not so: \(what)", file: file, line: line)
        snap("fehler")
    }

    private var title: String { name.split(separator: " ").last.map { String($0.dropLast()) } ?? name }

    func snap(_ what: String) {
        shots += 1
        let picture = XCUIScreen.main.screenshot()
        guard let folder = Self.folder else { return }
        try? picture.pngRepresentation.write(to: folder.appending(path: "\(title)-\(String(format: "%02d", shots))-\(what).png"))
    }

    private func note(_ file: String, _ text: String) {
        guard let folder = Self.folder else { return }
        let url = folder.appending(path: file)
        let old = (try? String(contentsOf: url, encoding: .utf8)) ?? ""
        try? (old + text + "\n").write(to: url, atomically: true, encoding: .utf8)
    }

    /// What Apple's own check finds on the page that is open.
    func audit(_ page: String, file: StaticString = #filePath, line: UInt = #line) {
        do {
            try app.performAccessibilityAudit { issue in
                let e = issue.element
                self.note("audit.txt", "\(self.title) | \(page) | \(issue.compactDescription) | \(e?.elementType.rawValue ?? 0) „\(e?.label ?? "")“ „\(e?.value as? String ?? "")“ \(e?.frame ?? .zero) | \(issue.detailedDescription)")
                return true
            }
        } catch {
            XCTFail("\(page): \(error)", file: file, line: line)
        }
    }
}
