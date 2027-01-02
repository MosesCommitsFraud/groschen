import UIKit
import XCTest

/// The preview without a server, page by page.
final class PreviewTests: Walk {
    private var sum: XCUIElement { thing(with: "noch offen") }
    private func row(_ title: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", title)).firstMatch }
    /// A card says first what is to be done.
    private func todo(_ title: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label CONTAINS %@ AND value == 'Du bist dran'", title)).firstMatch }
    private func any(_ title: String) -> XCUIElement { app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch }
    /// In the sheet, which lies above a bar with a page of the same name.
    private var save: XCUIElement {
        let all = app.buttons.matching(identifier: "Eintragen").allElementsBoundByIndex
        return all.first { $0.isHittable } ?? app.buttons["Eintragen"].firstMatch
    }
    /// On the pad.
    private func enter(_ amount: String) { for c in amount { tap(app.buttons[c == "," ? "Komma" : String(c)]) } }
    /// The filters are there while somebody searches.
    private func filter(_ chip: String, by choice: String) {
        if !app.buttons[chip].exists { tap(app.navigationBars.buttons["Suchen"]) }
        tap(app.buttons[chip])
        snap("filter-\(chip)")
        tap(app.buttons[choice])
    }
    private func back() { tap(app.navigationBars.buttons.element(boundBy: 0)) }

    func testOverview() {
        startPreview()
        snap("uebersicht")
        audit("Übersicht")
        XCTAssert(sum.label.contains("508,50"), sum.label)
        XCTAssertFalse(app.buttons["Status"].exists, "the filters are in the way")

        drag(0.75, 0.25)
        snap("gescrollt")
        XCTAssert(row("Druckerpapier").isHittable)
        drag(0.25, 0.8)

        tap(app.navigationBars.buttons["Suchen"])
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        field("Suchen").typeText("hotel")
        wait("only the hotel") { self.row("2 Übernachtungen").exists && !self.todo("Abendessen").exists }
        snap("suche")
        tap(app.buttons["Suche beenden"])
        wait("all again") { self.todo("Abendessen").exists }

        for (chip, choice, seen, gone) in [("Status", "Geprüft", "Taxi", "Frühstück"), ("Kategorie", "Übernachtung", "2 Übernachtungen", "Taxi"), ("Reise", "Messe Musterstadt", "2 Übernachtungen", "Super E10")] {
            filter(chip, by: choice)
            wait("\(chip) filters") { self.any(seen).exists && !self.any(gone).exists }
            XCTAssertEqual(value(app.buttons[chip]), choice)
            snap("gefiltert-\(chip)")
            filter(chip, by: "Alle")
            wait("\(chip) is off") { self.any(gone).exists }
        }
        filter("Zeitraum", by: "Letztes Jahr")
        tap(app.buttons["Filter entfernen"])
        wait("the button removes the filter") { self.todo("Abendessen").exists }
        tap(app.buttons["Suche beenden"])
        wait("the search is gone") { !self.app.buttons["Status"].exists }

        tap(row("2 Übernachtungen"))
        XCTAssert(app.navigationBars["Beleg"].waitForExistence(timeout: 10))
        back()
        XCTAssert(app.navigationBars["Belege"].waitForExistence(timeout: 10))
    }

    func testEntry() {
        startPreview(at: "Eintragen")
        snap("start")
        audit("Eintragen")
        // nothing is refused, not passed on
        tap(app.buttons["Weiter"])
        XCTAssertFalse(thing(with: "wofür").exists)
        enter("4,505")
        snap("betrag")
        tap(app.buttons["Weiter"])
        XCTAssert(thing(with: "4,50 € wofür").waitForExistence(timeout: 10))
        XCTAssertFalse(save.isEnabled)
        snap("wofuer")
        audit("Wofür")
        tap(app.buttons["Parken und Maut"])
        tap(field("Was war es?"))
        app.typeText("Parkuhr\n")
        wait("the keyboard is gone") { !self.app.keyboards.firstMatch.exists }
        tap(app.buttons["Datum"])
        tap(app.buttons["Gestern"])
        wait("the day is taken") { self.value(self.app.buttons["Datum"]) == "Gestern" }
        snap("ausgewaehlt")
        tap(save)
        XCTAssert(app.buttons["Fertig"].waitForExistence(timeout: 10))
        XCTAssert(thing(with: "4,50 €").exists)
        RunLoop.current.run(until: .now.addingTimeInterval(1))
        snap("eingetragen")
        audit("Eingetragen")
        tap(app.buttons["Fertig"])
        wait("the page is empty again") { self.value(self.thing("Betrag")) == "0 EUR" }
        open("Belege")
        wait("it is in the sum") { self.sum.label.contains("513,00") }
        reach(row("Parkuhr"))
        snap("in-der-liste")

        // guests can follow later
        open("Eintragen")
        enter("60")
        tap(app.buttons["Weiter"])
        tap(app.buttons["Bewirtung"])
        XCTAssert(field("Wer war dabei?").waitForExistence(timeout: 5))
        tap(save)
        XCTAssert(thing(with: "kannst du später ergänzen").waitForExistence(timeout: 10))
        tap(app.buttons["Fertig"])
    }

    func testCapture() {
        startPreview(at: "Eintragen")
        tap(app.buttons["Diktat"])
        answerSystem(["Erlauben", "Allow", "OK"])
        XCTAssert(app.buttons["Verwerfen"].waitForExistence(timeout: 10))
        snap("diktat")
        audit("Diktat")
        tap(app.buttons["Fertig"])
        XCTAssert(app.buttons["Eintragen"].waitForExistence(timeout: 10))
        snap("diktat-text")
        audit("Diktat, Text")
        tap(app.buttons["Verwerfen"])

        tap(app.buttons["Mehr"])
        snap("mehr")
        tap(app.buttons["Datei"])
        let cancel = app.buttons.matching(NSPredicate(format: "label IN %@", ["Abbrechen", "Cancel", "Schließen", "Close"])).firstMatch
        XCTAssert(cancel.waitForExistence(timeout: 15))
        snap("datei")
        cancel.tap()

        tap(app.buttons["Scannen"])
        XCTAssert(app.buttons["Aufnehmen"].waitForExistence(timeout: 15))
        snap("scan")
        audit("Scan")
        tap(app.buttons["Aufnehmen"])
        let pages = app.buttons.matching(NSPredicate(format: "label ENDSWITH 'ansehen'")).firstMatch
        XCTAssert(pages.waitForExistence(timeout: 30))
        tap(pages)
        XCTAssert(thing("Seite des Belegs").waitForExistence(timeout: 15))
        snap("scan-seiten")
        audit("Scan, Seiten")
        // the camera beneath has one too
        tap(app.navigationBars.buttons["Fertig"])
        XCTAssert(app.navigationBars["Belege"].waitForExistence(timeout: 30))
        snap("scan-uebernommen")
    }

    func testReceipt() {
        startPreview()
        tap(todo("Super E10"))
        snap("beleg")
        audit("Beleg")

        let right = app.buttons["Datum stimmt"]
        tap(right)
        wait("the doubt is gone") { !right.exists }

        reach(app.buttons["Betrag"])
        tap(app.buttons["Betrag"])
        // the first digit takes the place of what was there
        enter("80")
        snap("betrag")
        tap(app.buttons["Fertig"])
        wait("the new amount") { self.value(self.app.buttons["Betrag"]).contains("80,00") }

        tap(app.buttons["Datum"])
        snap("kalender")
        audit("Kalender")
        tap(app.datePickers.buttons.matching(NSPredicate(format: "label CONTAINS '14'")).firstMatch)
        wait("the new date") { self.value(self.app.buttons["Datum"]).contains("14. Januar") }

        tap(app.buttons["Kategorie"])
        tap(app.buttons["Fahrt"])
        wait("the new category") { self.value(self.app.buttons["Kategorie"]) == "Fahrt" }

        tap(app.buttons["Projekt"])
        snap("projekt")
        audit("Auswahl")
        tap(app.buttons["Nordwerk"])
        wait("the new project") { self.value(self.app.buttons["Projekt"]) == "Nordwerk" }
        snap("geaendert")

        tap(app.buttons["Mehr"])
        snap("mehr")
        tap(app.buttons["Verlauf"])
        XCTAssert(thing(with: "angelegt").waitForExistence(timeout: 10))
        snap("verlauf")
        tap(app.buttons["Schließen"])
        back()
        wait("the list follows") { self.row("Super E10").label.contains("80,00") }
    }

    func testQuestion() {
        startPreview()
        tap(todo("Abendessen"))
        snap("rueckfrage")
        audit("Rückfrage")
        type("Anna Beispiel und zwei Gäste", into: field("Antwort"))
        snap("antwort")
        tap(app.buttons["Antworten"])
        wait("it is answered") { !self.app.buttons["Antworten"].exists && self.thing(with: "zwei Gäste").exists }
        snap("beantwortet")

        tap(app.buttons["Teilnehmer"])
        XCTAssert(app.keyboards.firstMatch.waitForExistence(timeout: 10))
        app.typeText("Anna Beispiel\n")
        wait("the field is filled in") { self.value(self.app.buttons["Teilnehmer"]) == "Anna Beispiel" }
        snap("teilnehmer")
    }

    /// A server without an AI: the picture is there, and somebody enters what it says.
    func testFill() {
        startPreview(["-noAI", "YES", "-samples", "taxi"])
        XCTAssert(todo("Neuer Beleg").waitForExistence(timeout: 5))
        snap("liste")
        XCTAssert(todo("Neuer Beleg").label.contains("Ausfüllen"))

        // a new one opens by itself
        open("Eintragen")
        tap(app.buttons["Scannen"])
        tap(app.buttons["Aufnehmen"])
        XCTAssert(app.buttons.matching(NSPredicate(format: "label ENDSWITH 'ansehen'")).firstMatch.waitForExistence(timeout: 30))
        tap(app.buttons["Fertig"])
        XCTAssert(app.buttons["Weiter"].waitForExistence(timeout: 40))
        XCTAssert(thing("Seite des Belegs").isHittable, "the picture is hidden")
        enter("23,50")
        snap("betrag")
        audit("Ausfüllen")
        fillIn("Taxi zum Kunden")
        snap("fertig")

        // then the one that was there before
        tap(app.buttons["Nächster Beleg"])
        XCTAssert(app.buttons["Weiter"].waitForExistence(timeout: 10))
        XCTAssert(value(thing("Betrag")).hasPrefix("0 "), "the amount of the last one is still there")
        snap("naechster")
        enter("4")
        fillIn("Parken")
        tap(app.buttons["Fertig"])
        XCTAssert(app.navigationBars["Belege"].waitForExistence(timeout: 10))
        XCTAssertFalse(thing(with: "Ausfüllen").exists)
        // further down, after the ones of the demo
        reach(row("Taxi zum Kunden"))
        snap("alles-ausgefuellt")
    }

    /// From the amount to the page that says it is done. The date is missing and has to be given.
    private func fillIn(_ what: String) {
        tap(app.buttons["Weiter"])
        tap(field("Was war es?"))
        app.typeText(what + "\n")
        wait("the keyboard is gone") { !self.app.keyboards.firstMatch.exists }
        snap("was")
        XCTAssertFalse(save.isEnabled, "the date is missing")
        tap(app.buttons["Datum"])
        tap(app.buttons["Heute"])
        wait("the day is taken") { self.value(self.app.buttons["Datum"]) == "Heute" }
        tap(save)
        XCTAssert(app.buttons["Fertig"].waitForExistence(timeout: 10) || app.buttons["Nächster Beleg"].exists)
    }

    /// The same in the largest type: everything has to fit on one page.
    func testFillLargest() {
        startPreview(["-noAI", "YES"], largest: true)
        tap(todo("Neuer Beleg"))
        XCTAssert(app.buttons["Weiter"].waitForExistence(timeout: 10))
        XCTAssert(app.buttons["Weiter"].isHittable && app.buttons["0"].isHittable, "the pad does not fit")
        enter("4")
        snap("betrag")
        fillIn("Parken")
        XCTAssert(app.buttons["Fertig"].isHittable)
        snap("fertig")
    }

    func testPicture() {
        startPreview()
        tap(row("2 Übernachtungen"))
        tap(app.buttons["Seite 1 von 1"])
        let page = thing("Seite des Belegs")
        XCTAssert(page.waitForExistence(timeout: 15))
        snap("ganz")
        audit("Bild")
        XCTAssertEqual(value(page), "")
        page.doubleTap()
        wait("closer") { self.value(page) == "Vergrößert" }
        snap("doppelt-getippt")
        page.doubleTap()
        wait("whole again") { self.value(page) == "" }
        page.pinch(withScale: 3, velocity: 3)
        wait("closer with two fingers") { self.value(page) == "Vergrößert" }
        snap("zwei-finger")
        tap(app.buttons["Schließen"])
        XCTAssert(app.navigationBars["Beleg"].waitForExistence(timeout: 10))
    }

    func testDelete() {
        startPreview()
        tap(row("Frühstück"))
        tap(app.buttons["Mehr"])
        tap(app.buttons["Löschen"])
        let undo = app.buttons["Rückgängig"]
        XCTAssert(undo.waitForExistence(timeout: 5))
        snap("geloescht")
        undo.tap()
        wait("it is back") { self.row("Frühstück").exists }
        snap("wieder-da")

        row("Frühstück").swipeLeft()
        tap(app.buttons["Löschen"])
        wait("it is gone") { !self.row("Frühstück").exists }
    }

    func testTrip() {
        startPreview(at: "Reisen")
        snap("reisen")
        audit("Reisen")
        tap(row("Messe Musterstadt"))
        let refund = thing(from: "Du bekommst 5")
        XCTAssert(refund.waitForExistence(timeout: 10) && refund.label.contains("529,80"), refund.label)
        snap("reise")
        audit("Reise")

        tap(row("Mi, 13. Januar"))
        snap("mahlzeiten")
        tap(app.buttons["Mittagessen"])
        wait("a meal goes off") { self.thing(with: "518,60").exists }
        touch(0.5, 0.12)
        snap("mittagessen")

        // two days over one night
        drag(0.3, 0.9)
        tap(app.buttons["Ende"])
        snap("kalender")
        tap(app.datePickers.buttons.matching(NSPredicate(format: "label CONTAINS '14'")).firstMatch)
        tap(app.buttons["Fertig"])
        let without = app.switches["Ohne Übernachtung"]
        XCTAssert(without.waitForExistence(timeout: 10))
        reach(without)
        let before = thing(from: "Du bekommst").label
        snap("zwei-tage")
        // the element is as wide as the row, the switch is at its end
        without.switches.firstMatch.exists ? without.switches.firstMatch.tap() : without.tap()
        wait("one day instead of two") { self.value(without) == "1" && self.thing(from: "Du bekommst").label != before }
        snap("ohne-uebernachtung")
    }

    func testConnect() {
        // what a test puts there itself does not arrive
        startPreview(["-clipboard", "GR1-KAPUTT"], at: "Einstellungen")
        snap("einstellungen")
        audit("Einstellungen")
        tap(app.buttons["Geräte"])
        XCTAssert(thing("BUERO-PC").waitForExistence(timeout: 10))
        snap("geraete")
        audit("Geräte")
        tap(app.buttons["Gerät hinzufügen"])
        XCTAssert(thing("QR-Code zum Verbinden").waitForExistence(timeout: 10))
        snap("geraet-verbinden")
        audit("Gerät verbinden")
        tap(app.buttons["Schließen"])
        tap(app.buttons["Schlüssel erstellen"])
        XCTAssert(thing("Wiederherstellungsschlüssel").waitForExistence(timeout: 10))
        snap("schluessel")
        tap(app.buttons["Schließen"])
        reach(app.buttons["Dieses iPhone trennen"])
        XCTAssertFalse(app.buttons["Alles auf dem Server löschen"].exists, "that is for an admin to decide")
        back()

        endPreview()
        tap(app.buttons["Geräte"])
        XCTAssert(app.buttons["Code einfügen"].waitForExistence(timeout: 10))
        snap("verbinden")
        audit("Verbinden")

        tap(app.buttons["Code einfügen"])
        answerSystem(["Einsetzen erlauben", "Allow Paste"])
        let alert = app.alerts.firstMatch
        XCTAssert(alert.waitForExistence(timeout: 10) && alert.staticTexts.matching(NSPredicate(format: "label CONTAINS 'kein Code von Groschen'")).firstMatch.exists)
        snap("kaputter-code")
        tap(alert.buttons["OK"])

        tap(app.buttons["Code scannen"])
        answerSystem(["Erlauben", "Allow", "OK"])
        snap("code-scannen")
        tap(app.buttons["Schließen"])
        XCTAssert(app.buttons["Code scannen"].waitForExistence(timeout: 10))
    }

    /// The samples go, and what is there is one's own.
    private func endPreview() {
        let preview = app.switches["Vorschau mit Beispielen"]
        reach(preview)
        XCTAssertEqual(value(preview), "1")
        preview.switches.firstMatch.exists ? preview.switches.firstMatch.tap() : preview.tap()
        wait("the preview is over") { self.value(preview) == "0" }
        snap("ohne-vorschau")
    }

    func testCalendar() {
        startPreview(at: "Kalender")
        snap("monat")
        audit("Kalender")
        XCTAssert(thing(with: "Januar").exists)
        tap(row("Fr, 15. Januar"))
        XCTAssert(row("2 Übernachtungen").waitForExistence(timeout: 5))
        snap("tag")
        tap(row("2 Übernachtungen"))
        XCTAssert(app.navigationBars["Beleg"].waitForExistence(timeout: 10))
        back()
        tap(row("Fr, 15. Januar"))
        tap(row("Übernachtung, 1 Beleg"))
        XCTAssert(thing(with: "Übernachtung, Januar").waitForExistence(timeout: 5))
        XCTAssert(row("2 Übernachtungen").exists)
        snap("wofuer")
        audit("Ausgaben")
        back()
        tap(app.buttons["Vorheriger Monat"])
        XCTAssert(thing(with: "Dezember").waitForExistence(timeout: 5))
        snap("davor")
        tap(app.buttons["Heute"])
        XCTAssert(thing(with: "Januar").waitForExistence(timeout: 5))
    }

    /// What can be looked at in the settings, and the little that can be changed there.
    func testSettings() {
        startPreview(at: "Einstellungen")
        tap(app.buttons["KI"])
        XCTAssert(thing(with: "Liest deine Belege").waitForExistence(timeout: 10))
        snap("ki")
        audit("KI")
        back()
        tap(app.buttons["Speicher"])
        XCTAssert(thing(with: "Belege auf dem Server").waitForExistence(timeout: 10))
        XCTAssertFalse(app.buttons.matching(NSPredicate(format: "label ENDSWITH 'freigeben'")).firstMatch.exists)
        snap("speicher")
        audit("Speicher")
        back()
        tap(app.buttons["Kategorien"])
        XCTAssert(thing("Bewirtung").waitForExistence(timeout: 10))
        XCTAssertFalse(app.navigationBars.buttons["Neue Kategorie"].exists)
        snap("kategorien")
        audit("Kategorien")
        back()
        tap(app.buttons["Über Groschen"])
        for name in ["Datenschutz", "Hilfe", "Lizenzen"] { XCTAssert(thing(name).waitForExistence(timeout: 10), name) }
        snap("ueber")
        audit("Über Groschen")
        back()

        for look in ["Dunkel", "Hell"] {
            tap(app.buttons["Darstellung"])
            tap(app.buttons[look])
            wait("it is set") { self.value(self.app.buttons["Darstellung"]) == look }
            snap(look)
            // the page for the amount is always light, and must not take the others with it
            open("Eintragen")
            snap("\(look)-eintragen")
            open("Belege")
            snap("\(look)-belege")
            open("Einstellungen")
        }
        tap(app.buttons["Darstellung"])
        tap(app.buttons["Automatisch"])
    }

    /// An iPhone that belonged to another server and still has two things for it. The launch argument sets that up.
    func testOtherServer() {
        launch(["-otherServer", "YES"])
        // what an earlier run has left counts as well
        let waiting = thing(from: "Noch nicht gesendet: ")
        XCTAssert(waiting.waitForExistence(timeout: 20))
        snap("nicht-gesendet")
        tap(app.buttons["Code einfügen"])
        answerSystem(["Einsetzen erlauben", "Allow Paste"], within: 2)
        tap(app.buttons["Verbinden"])
        let alert = app.alerts["Anderer Server"]
        XCTAssert(alert.waitForExistence(timeout: 10))
        snap("frage")
        tap(alert.buttons["Abbrechen"])
        wait("nothing has happened") { !alert.exists && self.app.buttons["Verbinden"].isHittable }
        XCTAssert(waiting.exists)

        tap(app.buttons["Verbinden"])
        tap(alert.buttons["Löschen und verbinden"])
        snap("verbindet")
        // that server does not exist: whoever is not connected has lost nothing
        wait("it says that it did not work", for: 60) { self.app.buttons["Verbinden"].exists && self.thing(with: "nicht erreichbar").exists }
        snap("nicht-verbunden")
        tap(app.buttons["Abbrechen"])
        XCTAssert(waiting.waitForExistence(timeout: 10))
        snap("nichts-verloren")
    }

    /// The same way with the largest type: everything has to be there and can be reached. Best run in the dark:
    /// `ios/walk.py … --dark`.
    func testLargest() {
        startPreview(largest: true)
        snap("uebersicht")
        audit("Übersicht")
        filter("Status", by: "Rückfrage")
        for chip in ["Status", "Zeitraum", "Kategorie", "Reise"] { XCTAssert(app.buttons[chip].exists, chip) }
        wait("it filters") { self.todo("Abendessen").exists && !self.row("Taxi").exists }
        tap(app.buttons["Suche beenden"])

        open("Eintragen")
        enter("4,50")
        snap("betrag")
        audit("Betrag")
        tap(app.buttons["Weiter"])
        snap("wofuer")
        audit("Wofür")
        reach(app.buttons["Sonstiges"])
        // by its title all the way down; a short swipe lets it spring back
        for _ in 0..<3 where thing(with: "wofür").exists {
            let title = thing(with: "wofür").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
            title.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.97)))
            _ = thing(with: "wofür").waitForNonExistence(timeout: 3)
        }
        open("Belege")

        // further down than one page
        reach(todo("Abendessen"))
        tap(todo("Abendessen"))
        snap("beleg-oben")
        audit("Beleg")
        type("Zwei Gäste", into: field("Antwort"))
        snap("antwort")
        tap(app.buttons["Antworten"])
        wait("it is answered") { !self.app.buttons["Antworten"].exists }
        for name in ["Händler", "Teilnehmer", "Anlass"] { reach(app.buttons[name]) }
        snap("beleg-mitte")
        audit("Beleg, Mitte")
        for name in ["Bezahlt mit", "Steuer", "Währung", "Reise", "Projekt"] { reach(app.buttons[name]) }
        snap("beleg-unten")
        audit("Beleg, unten")
        back()

        open("Reisen")
        snap("reisen")
        tap(row("Messe Musterstadt"))
        snap("reise-oben")
        audit("Reise")
        reach(row("Fr, 15. Januar"))
        snap("reise-tage")
        audit("Reise, Tage")
        reach(thing(from: "Du bekommst"))
        for _ in 0..<12 { drag(0.75, 0.3) }
        snap("reise-unten")
        audit("Reise, unten")
        back()

        open("Kalender")
        snap("kalender")
        audit("Kalender")

        open("Einstellungen")
        snap("einstellungen")
        audit("Einstellungen")
        for page in ["Geräte", "KI", "Speicher", "Kategorien", "Über Groschen"] {
            tap(app.buttons[page])
            XCTAssert(app.navigationBars[page].waitForExistence(timeout: 10))
            snap(page)
            audit(page)
            back()
        }
        endPreview()
        tap(app.buttons["Geräte"])
        for name in ["Code scannen", "Code einfügen"] { reach(app.buttons[name]) }
        snap("verbinden")
        audit("Verbinden")
    }
}
