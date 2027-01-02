# Plan

[English](PLAN.md)

Stand: 02.01.2027. Alle Meilensteine sind gebaut, Server und Windows-Installer veröffentlicht. Getestet ist alles nur mit erfundenen Belegen und nachgebauter KI, auf keinem echten iPhone und keinem Windows-PC mit Bildschirm. Was dafür noch fehlt, steht unter [Offen](#offen). Dieses Dokument gilt für alles, was gebaut wird, und wird bei jeder Änderung nachgezogen. Kurzfassung der Arbeitsregeln: [`CLAUDE.md`](../CLAUDE.md).

## Ziel

Foto machen oder Datei teilen, fertig. Die KI auf dem eigenen Server liest aus, was es ist, wer es ausgegeben hat, wofür und wie viel. Mitarbeiter sehen ihre Spesen, Admins sehen alle, prüfen sie und stellen sie zusammen.

- iPhone-App (SwiftUI, kein iPad, kein Android), Desktop-App (GPUI), Server als Container.
- **Windows zuerst.** Die Desktop-App muss dort vollständig funktionieren, der Mac kommt danach.
- Oberfläche nur auf Deutsch. Alles andere im Repo ist englisch, siehe [Sprache](#sprache).

**Zurückgestellt:** DATEV. Steuer wird trotzdem je Satz gespeichert, damit es später ohne Umbau geht.

**Später, nicht Teil dieses Plans:** Reisen und Übernachtungssätze im Outlook-Kalender, Kunden aus dem ERP über MCP, Kilometergeld, Abgleich mit der Firmenkreditkarte.

## Entscheidungen

| Thema | Entscheidung |
|---|---|
| Vertrauen | Der Server darf Belege lesen, weil KI und Admins sie sehen müssen. Die Übertragung ist verschlüsselt |
| Datenhaltung | Der Server hat den gültigen Stand, Geräte haben eine Kopie und einen Postausgang |
| Originale | Unveränderliche Dateien, benannt nach SHA-256. SQLite enthält nur die Daten dazu. Nie geprüfte, gelöschte Belege verschwinden nach 30 Tagen |
| KI | Jedes Modell mit OpenAI-kompatibler Schnittstelle. Leere Einstellung = das Modell, das gerade läuft. Nie ein bestimmtes Modell voraussetzen |
| Zugang von unterwegs | Gerät → iroh → Server → KI. Die Geräte sprechen nie direkt mit der KI. Ausgehend, verschlüsselt, direkt oder über ein Relay. Kein VPN, kein offener Port |
| Anmeldung | Kein Konto, kein Passwort. Das gekoppelte Gerät ist die Anmeldung |
| Gemeinsamer Code | Ein Kern in Rust für Server, Desktop und iPhone |
| Aufbewahrung | 8 Jahre ab Ende des Jahres, in dem der Beleg entstand oder zuletzt geprüft wurde, je nachdem, was später ist |

## Anmeldung und Rechte

Der Schlüssel eines Geräts liegt im Schlüsselspeicher des Systems.

1. **Einladung**, der Normalfall: Ein Admin gibt in der Desktop-App einen Namen ein und bekommt einen Code nur für diese Person, als QR-Code und als Text. Er gilt einmal und sieben Tage lang. Wer ihn benutzt, ist sofort dabei. Ein neuer Code für dieselbe Person macht den alten wertlos.
2. **Firmencode**, für viele auf einmal: Wer ihn hat, gibt seinen Namen ein und wartet, bis ein Admin ihn hereinlässt. Vorher sieht und sendet das Gerät nichts. Beide Bildschirme zeigen dieselben sechs Ziffern, berechnet aus den Schlüsseln von Server und Gerät: Stimmen sie überein, ist es dieses Gerät und niemand Fremdes mit geliehenem Namen.
3. Weitere eigene Geräte koppelt die Person mit einem QR-Code von einem bestätigten Gerät.
4. Gerät verloren: Admin sperrt es und lädt dieselbe Person neu ein. Wird eine Person gesperrt, enden auch ihre offenen Codes.
5. Alle Geräte verloren: Der **Wiederherstellungsschlüssel** der Person gilt wie der Code eines eigenen Geräts, aber so lange, bis ein neuer erstellt wird. Der Server speichert nur seinen Hash; das Gerät, das ihn erstellt hat, kann ihn wieder zeigen.

Beide Codes sind zufällig und lang, und sie nennen den Server und seinen Schlüssel. Ohne Code kommt niemand bis zur Anmeldung, deshalb braucht es weder E-Mail-Adresse noch Passwort.

Die iPhone-App läuft auch ohne Server: Belege bleiben auf dem Gerät und werden gesendet, sobald es gekoppelt ist. Bis dahin darf dort alles gelöscht werden, und was gelöscht wurde, wird nie gesendet.

**Löschen und Speicher** sind Sache der Admins. Sie legen für die ganze Firma fest, in der Desktop-App unter „Verwaltung“:

| | Anfangs | Auswahl |
|---|---|---|
| Welche eigenen Belege und Reisen jemand löschen darf | offene: kein Admin hat rückgefragt oder abgelehnt | offene, alle ungeprüften, keine |
| Ob jemand alles Eigene auf dem Server auf einmal löschen darf | nein | nein, ja |
| Nach welcher Zeit Geräte Originale freigeben, die auf dem Server liegen und nicht geöffnet wurden | nie | nie, 7, 30 oder 90 Tage |

Admins dürfen Ungeprüftes immer löschen. Geprüftes bleibt, egal was eingestellt ist. Die ersten beiden setzt der Server durch, jedes Gerät bekommt alle drei mit dem Abgleich und bietet nur an, was erlaubt ist. Auch ohne Einstellung behält ein Gerät höchstens 500 MB, die es wieder laden kann. Das iPhone folgt den Regeln und hat keine Einstellungen dafür.

| | Mitarbeiter | Admin |
|---|---|---|
| Eigene Belege erfassen, ansehen, ändern | ja, ändern bis „geprüft“ | ja |
| Belege anderer ansehen und herunterladen | nein | ja, nur in der Desktop-App |
| Prüfen, Rückfrage, Ablehnen, Auszahlen, Zusammenstellen | nein | ja |
| Personen einladen und bestätigen, Geräte sperren | nein | ja |
| Kategorien anlegen und ändern, festlegen, was gelöscht werden darf | nein | ja |

Der Server prüft bei **jeder** Anfrage, wem ein Beleg gehört. Admin-Rechte vergibt nur die Verwaltungsseite. Der Admin-Bereich fragt zusätzlich nach Windows Hello oder Touch ID, sofern eingerichtet, und nach einer Bestätigung an diesem Computer eine Woche lang nicht noch einmal.

## Beleg

**Felder:** was, wer, Anlass, Händler, Datum, Brutto, Netto und Steuer je Satz, Währung, Zahlart, Kategorie, Reise, Kunde oder Projekt, Kostenstelle. Die KI schlägt alles vor, alles ist änderbar. Kategorien und Kostenstellen kommen aus Listen, die der Admin pflegt. Nur Admins legen Kategorien an, ändern oder verbergen sie: Alle anderen weist der Server ab, und das iPhone zeigt sie nur an. Schickt eine ältere App noch eine eigene, erfährt die Person davon, und der Beleg kommt ohne Kategorie an. Die Kostenstelle ist pro Person vorbelegt und Sache derer, die prüfen: Das iPhone fragt nicht danach und zeigt sie nur, wenn etwas daran nicht stimmt.

**Status:** `wird gelesen → offen → geprüft → erstattet`, dazu `Rückfrage` und `abgelehnt`, jeweils mit Text.

**Auszahlen:** Groschen bewegt kein Geld. Der Admin zahlt wie immer und sagt es in Groschen. Eine Auszahlung gehört zu einer Person und enthält geprüfte Belege und Reisen; jeder Beleg und jede Reise merkt sich Auszahlung, Zeit und Betrag. Was mit einer Firmenkarte bezahlt wurde, ist nie dabei. Zurücknehmen lässt sich eine Auszahlung nur als Ganzes. **Ablehnen** braucht einen Grund, und die Person sieht ihn. Abgelehntes zählt in keiner Summe und steht in keiner Zusammenstellung.

- **Bilder:** Das Handy erkennt den Text zusätzlich selbst und schickt ihn mit. So funktioniert es auch mit Modellen, die keine Bilder lesen.
- **PDFs:** Zuerst der enthaltene Text. Vorschaubilder erzeugt das Gerät, damit der Server klein bleibt.
- **E-Rechnungen** (ZUGFeRD, XRechnung): XML direkt lesen, ohne KI.
- **Gegenprüfung:** Hat nur die KI den Betrag gesehen, also ohne erkannten Text und Kassencode, ist er immer markiert. Dazu Summen, Steuersätze, Datum, doppelte Belege und der TSE-QR-Code deutscher Kassenbons. Unsichere Werte sind markiert, nie still geraten.
- **KI nicht erreichbar:** Der Beleg bleibt gespeichert und wird später gelesen. Von Hand ausfüllen geht immer; mit Betrag, Datum und Bezeichnung gilt er als offen, und was eingetragen ist, überschreibt die KI nie.
- **Gar keine KI eingerichtet:** Groschen funktioniert trotzdem. Ein neuer Beleg ist sofort offen und trägt „Ausfüllen“, bis Betrag und Datum da sind. Das Original bleibt am Beleg und steht beim Eintragen neben oder über den Feldern, mit dem Betrag als erstem Feld. Danach geht es zum nächsten unausgefüllten Beleg. E-Rechnungen und Kassencodes werden weiter ausgelesen, doppelte Belege weiter erkannt. Nirgends steht „Wird gelesen“ oder „Neu lesen“.
- **Diktat:** füllt Felder oder legt einen Beleg ohne Foto an.
- **Protokoll:** Jede Änderung mit Person, Zeit und altem Wert.

## Oberfläche

### iPhone

- Fünf Seiten in einer Leiste unten: Belege, Kalender, Eintragen, Reisen, Einstellungen. **Das Plus steht immer in der Mitte**, es sind also drei Seiten oder fünf, nie vier. Die App startet bei **Eintragen**, nie in der Kamera.
- **Eintragen** wie in einer Bezahl-App: großer Betrag und Ziffern auf voller Farbe. „Weiter“ fragt, wofür und wann, danach kommt die Bestätigung mit der Münze. Von hier geht es auch zu Scannen, Diktat und Datei.
- **Belege:** oben, was noch offen ist, immer, auch beim Suchen. Darunter, was diesen Monat und insgesamt ausgegeben wurde: Die App sammelt alle Spesen, nicht nur die offenen. Dann eine Karte für alles, was auf die Person wartet, und der Rest nach Monat. Suche und Filter erscheinen erst über die Lupe.
- **Kalender:** ein Monat mit dem Betrag an jedem Tag, darunter, wofür das Geld war, als schlichte Liste mit Betrag und Anzahl der Belege. Ein Tipp auf einen Tag oder eine Kategorie zeigt die Belege.
- **Einstellungen:** Geräte (koppeln, Wiederherstellungsschlüssel, trennen), KI (an oder aus für die eigenen Belege, das Modell für Admins), Speicher auf dem Server und auf dem iPhone und die Kategorien (beides nur zum Ansehen), hell oder dunkel, Sperre, Über Groschen (Version, Datenschutz, Hilfe, Lizenzen) und ein Schalter für die Vorschau mit erfundenen Belegen. Die Vorschau ist aus, bis jemand sie einschaltet.
- **Was man antippen kann, sieht auch so aus:** Zeilen, die etwas öffnen oder ändern, liegen zusammen auf einer grauen Fläche mit Linien dazwischen und einem Pfeil, einzelne Symbole auf einem grauen Kreis (`Panel`, `roundKey`). Was nur zu lesen ist, steht auf der Seite selbst.
- **Solange jemand wartet,** dreht sich eine flache Münze um ihre Kante (`TurningCoin`): Verbinden, Aktualisieren, Gesprochenes aufschreiben. Ein Beleg, der gelesen wird, bewegt sich nicht: Er ist eine blasse Münze mit einem Beleg darauf und den Worten „Wird gelesen“, und dreht sich einmal auf seine Kategorie um, sobald er gelesen ist. Keine Punktraster, keine Balken.
- **Beleg:** Münze, Titel und Betrag in der Mitte. Darunter entweder die eine Sache, die zu tun ist, oder der Stand (eingetragen, geprüft, erstattet). Jeder Wert ist eine Zeile, ein Tipp öffnet den Schritt dafür.
- **Mitteilungen:** eine Rückfrage, eine Auszahlung („84,20 € ausgezahlt“) und eine Ablehnung mit ihrem Grund. Das iPhone merkt es selbst, es gibt keinen Push-Dienst. Was entschieden wurde, bevor es verbunden war, wird nicht noch einmal gemeldet.
- **Teilen-Erweiterung:** Bilder, PDFs und XML aus Mail, Dateien und anderen Apps landen direkt in Groschen.

### Desktop

- Start ist die **Übersicht**: oben die Zahlen, auf die es ankommt, jede führt zu dem, woraus sie besteht: noch offen, auszuzahlen (Admins), du bist dran, zu prüfen. Darunter die Ausgaben im Monat oder Jahr, als Balken mit einer Tabelle nach Kategorie, Reise oder Person in derselben Karte. Daneben, was auf die Person wartet, erst was zu tun ist und dann wofür, und die neuesten Belege; im kleineren Fenster steht das untereinander.
- Links eine Leiste, die zur Übersicht und zu den Belegen führt: nach dem, was zu tun ist (Du bist dran, Zu prüfen, Auszahlen, Erledigt), nach Reise und, für Admins, nach Person. Die Überschriften „Reisen“ und „Personen“ öffnen deren Seiten. Sie reicht über die ganze Höhe: Oben stehen der Name der App als Schriftzug, dann der Firmenname, unter dem Admins zwischen allen und den eigenen Belegen wählen, und die Suche, unten die Einstellungen. Sie lässt sich mit dem Knopf über der Seite oder Strg+B bis auf die Icons einklappen und gleitet dabei. Im schmalen Fenster wird daraus ein Menü in der Titelleiste.
- Der Streifen über der Seite nennt die Seite nicht noch einmal: Er klappt die Leiste ein, sagt, was gerade läuft, und hat „Neuer Beleg“.
- **Einstellungen:** Ihre Bereiche stehen in der Leiste anstelle der Seiten, Esc führt zurück. Allgemein (Farben, Animationen, Start, Prüfen, Zusammenstellen), Zugang (Wiederherstellungsschlüssel, trennen, alles löschen, wo es erlaubt ist), Geräte, Nutzung, KI, Speicher, für Admins Verwaltung (Personen, Listen, Löschen und Speicher, Tagegeld), Tastatur, Über Groschen.
- **Nutzung** zeigt für 30 Tage oder 12 Monate, wie viele Belege eingetragen wurden, als Foto, PDF oder E-Rechnung, wer die Felder ausgefüllt hat und was sie an Platz brauchen, aufgeschlüsselt nach Person oder Modell.
- **Solange etwas lädt,** läuft ein Stück eines dünnen Rings um. Was schneller geht, zeigt keinen.
- Strg+K öffnet ein **Befehlsmenü**, das Belege, Reisen, Personen, Seiten und Befehle findet.
- **Prüfen am Stück** (Admins): der Beleg, das Gelesene und je eine Taste für Geprüft, Rückfrage, Ablehnen und Überspringen. Auffälliges kommt zuerst.
- Die Belege sind eine Tabelle, sortierbar über die Spaltenköpfe. Ein Beleg öffnet sich als Blatt von rechts mit Bild und Feldern nebeneinander, die Liste bleibt dahinter. Mit der Tastatur bedienbar.
- „Neuer Beleg“ fragt, woher er kommt: Datei, von Hand oder Diktat.
- Dateien hineinziehen, auch Anhänge aus Outlook.
- Summen nach Zeitraum, Kategorie, Reise, Projekt und Kostenstelle.
- Diktat wie auf dem iPhone.

### Admin

- Derselbe Aufbau mit allen Personen, kein eigenes Programm.
- Beleg ansehen, prüfen, rückfragen, ablehnen, Original herunterladen.
- **„Fragen“:** ein Gespräch mit der KI der Firma über die Belege, die man sehen darf. Sie hat keine Werkzeuge und ändert nichts. Alle Summen rechnet der Server vorher aus; ein Betrag in der Antwort, der in keinem Beleg und keiner Summe steht, wird gemeldet. Belege in der Antwort öffnen sich mit einem Klick. Zu einer Frage lassen sich Belege nehmen, bei der Frage selbst oder aus dem Menü eines Belegs, und eine Frage lässt sich diktieren. Gespräche stehen nach Tagen geordnet, lassen sich durchsuchen, benennen und löschen und bleiben nur auf dem Computer. Beim Öffnen der Seite springt die Tastatur nicht ins Feld. Belege von Personen, die die KI nicht nutzen, fehlen, und die Antwort sagt, wie viele.
- **„Monatsabschluss“ (Admins):** was in einem Monat noch fehlt, jeweils mit dem Weg dorthin, die Summen je Person, bei genug Platz nebeneinander, und ein Knopf, der PDF und Excel in einen Ordner schreibt. Ersetzt wird dort nichts.
- Admins wählen bei „Neuer Beleg“, wessen Beleg es ist.
- **„Auszahlen“:** links alle, die etwas bekommen, mit ihrer Summe, darunter die bisherigen Auszahlungen. Rechts, was darin steckt, jeder Posten lässt sich weglassen, und ein Knopf: „Ausgezahlt“. Ein Hinweis bietet an, es rückgängig zu machen. Was noch ungeprüft ist, steht darunter.
- **„Listen“:** Kategorien, Kostenstellen sowie Kunden und Projekte, jeweils als Tabelle mit den Belegen und der Summe des Jahres. Die Zeile für einen neuen Eintrag steht immer oben, was nicht mehr angeboten wird, darunter.
- **„Spesensätze“:** die Sätze im Inland als drei große Zahlen, darunter die Tabelle der anderen Orte, nach Jahr und mit Suche. Ein Satz lässt sich berichtigen, ab einem späteren Tag durch einen neuen ablösen oder löschen, und ein Ort lässt sich hinzufügen.
- Was ein Admin speichert, wird kurz bestätigt. Die iPhone-App hat davon nichts: Sie ist für die eigenen Belege da.
- **Seite einer Person:** was offen ist, was dieses Jahr ausgezahlt wurde und was auf die Prüfung wartet, die letzten Auszahlungen, Geräte und Zugang.
- Zusammenstellung auf einen Blick: wer, was, wofür, wie viel. Als PDF mit Summen und Belegen, als ZIP der Originale und als Excel.

### Gestaltung

- Ruhig, modern, einheitlich. Ein gemeinsamer Satz Farben, Abstände und Schriftgrößen für alle Apps, hell und dunkel.
- **Text nur, wo er gebraucht wird:** keine Untertitel, die den Titel wiederholen, keine Erklärtexte. Leere Zustände: ein Satz, eine Aktion.
- **Phosphor-Icons, nie Lucide.** Keine Funkel-Symbole für KI.
- Beträge mit Tabellenziffern, rechtsbündig.
- Änderbare Werte sehen antippbar aus. Knöpfe stehen in einer Flucht.
- **Schrift:** Familjen Grotesk (OFL) auf dem iPhone. Am Desktop Geist (OFL), die sich klein auf einem Computerbildschirm besser liest, und Geist Mono für Spaltenköpfe, Zähler und Tasten; dort ist Familjen Grotesk nur der Schriftzug „Groschen“. Alles liegt in `crates/app/assets/fonts/`.
- **Farbe:** Minze `#35D98F` ist die Farbe der App. Am Desktop steht sie nur für die eine wichtige Aktion, die Auswahl und Erledigtes, Bernstein für alles, was auf jemanden wartet, alles andere ist neutral. Am iPhone ist auch „Du bist dran“ Minze.
- Desktop: ruhiges Arbeitsfenster. Jede Seite liegt auf einem Grund, geteilt durch Haarlinien, die Leiste links ist etwas abgesetzt; Karten und Tabellen haben einen feinen Rand. Tabellenzeilen mit Haarlinien und dem Zeichen der Kategorie davor, der Stand wie auf dem iPhone: seine Münzen und daneben das Wort. Spaltenköpfe sind klein, in Großbuchstaben und dicktengleich. Felder stehen als Zeilen in Karten (Name links, Wert rechts), ein leerer Wert heißt „Leer“, was fehlt oder unsicher ist, hat eine bernsteinfarbene Zeile. Die Hauptaktion steht rechts.
- **Diagramme:** schlichte Balken in einer Farbe mit eckigen Kanten, darunter eine Haarlinie, nur das erste und das letzte Datum. Kein Raster, keine Legende, keine Verzierung. Der Balken unter dem Zeiger behält seine Farbe, die anderen treten zurück, ein kleines Feld nennt Tag, Belege und Beträge. Unter dem Diagramm stehen dieselben Zahlen als Tabelle.
- Bewegung nur, wo sie etwas erklärt: Das Blatt gleitet herein, eine Seite kommt weich herein, die Leiste links gleitet beim Einklappen, die Auswahl in einem Umschalter wandert hinüber, die Münzen drehen sich um, wenn ein Beleg geprüft ist, Ziffern rollen weiter, wenn sich ein Betrag ändert. Wer im System weniger Bewegung eingestellt oder die Animationen in den Einstellungen ausgeschaltet hat, sieht keine.
- iPhone: Der Grund ist neutral, dazu **eine** kräftige Farbe: Minze `#35d98f`, für das Eintragen, den Hauptknopf und alles, was auf die Person wartet. Darauf steht nur Dunkles (`#101213`), nie Weiß. Als Textfarbe auf Weiß `#007e3b`. Schrift ist Familjen Grotesk (OFL), die Dateien liegen für alle Apps in `crates/app/assets/fonts/`. Farben und Schrift stehen nur in `ios/Shared/Theme.swift`.
- iPhone: Vor jedem Beleg steht eine **Münze** mit der Kategorie. Blass mit einem Beleg darauf: wird gelesen. Hell: offen. Minze: du bist dran. Dunkel mit einer zweiten dahinter: geprüft. Drei: erstattet. Mit einem Kreuz: abgelehnt. Das Wort steht daneben, außer bei „Offen“. Eine Sache pro Bildschirm.
- iPhone: Glas nur für Bedienelemente, Überschriften ohne Blase, Filter ohne Symbole, kein Logo über der Liste.
- Diktat schreibt live ins Feld und lässt es danach offen. Auf dem iPhone ist es ein Blatt wie jeder andere Schritt: die Worte groß, darunter, wie laut es ist, ein Knopf in Minze. Keine Blase, kein Rot.
- Nichts, was nach Baukasten oder KI-generiert aussieht: keine Zierverläufe, kein Glanz, keine Illustrationen.

### Icon

Die **Münzreihe**: drei Münzen hintereinander, flach, ohne Verlauf und Schatten.

| Datei | Wofür |
|---|---|
| `assets/icon.svg` | Windows, Mac, GitHub |
| `assets/icon-ios.svg` | iPhone, ohne runde Ecken, die schneidet iOS selbst |
| `assets/icon-klein.svg` | bis 32 Pixel, etwa Taskleiste: nur zwei Münzen, damit die Zwischenräume offen bleiben |

Grund Minze `#35D98F`, Münzen `#101213`. Die Minze ist auch die Farbe der Apps. Form und Farben nicht ohne Rückfrage ändern.

## Server und Verwaltungsseite

Der Server lässt sich als Agent Plugin installieren und bringt eine Seite nach dem Standard MCP Apps mit: Personen mit ihren Geräten, Admin-Rechte, Firmencode, Status und KI, Speicher, Sicherung. Sie ist für den da, der den Server betreibt, und hat nur, was nirgends sonst geht. Was Admins im Alltag tun (Belege, Kostenstellen, Listen, Spesensätze), steht in der Desktop-App und nicht noch einmal hier. Belege selbst zeigt sie nicht.

Jeder Knopf antwortet neben sich: was er gerade tut, dass es geklappt hat oder warum nicht. Die Seite kommt ohne HTML-Formulare aus, weil die Plattform sie in ihrem Rahmen stillschweigend blockiert.

- Kommt mit 512 MB Arbeitsspeicher, einem Prozessorkern und schreibgeschütztem Container aus.
- Daten liegen in einem benannten Volume, weil Plugin-Plattformen oft keine Ordner des Hosts zulassen.
- Ein zweiter Speicherort lässt sich eintragen (S3-kompatibel oder WebDAV, etwa ein NAS). Dorthin wird jede Nacht gesichert. Nach dem Zurückspielen schicken die Geräte nach, was seitdem dazukam.
- Buchungsbelege müssen 8 Jahre aufbewahrt werden. Das Löschen ist bis dahin gesperrt.

## Reisen und Spesensätze

Reise mit Beginn, Ende und Ort. Sätze haben einen Gültigkeitszeitraum und sind änderbar.

| Inland 2027 | |
|---|---|
| An- und Abreisetag, ab 8 Stunden | 14 € |
| Voller Tag | 28 € |
| Übernachtung ohne Beleg | 20 € |
| Kürzung bei gestelltem Frühstück | 5,60 € |
| Kürzung bei gestelltem Mittag- oder Abendessen | je 11,20 € |

Auslandssätze aus dem BMF-Schreiben vom 22.12.2026.

## Meilensteine

Der Reihe nach. Jeder endet lauffähig, mit Tests, neuer Version und aktualisiertem Plan.

### 1. Gerüst

- [x] Workspace, Bauprofile und CI für Windows, Server und iPhone
- [x] Server mit Datenbank, Kopplung, Personen, Geräten und Rollen
- [x] Verbindung über iroh, auch aus einem fremden Netz (geprüft nur über das Relay, ohne direkten Weg)
- [x] Verwaltungsseite und Image
- [x] Leere Apps für Windows und iPhone, die sich koppeln lassen, mit gemeinsamen Farben und Icon

*Fertig, wenn Tests belegen, dass niemand fremde Belege abrufen kann und ein unbestätigtes oder gesperrtes Gerät nichts bekommt.*

### 2. Belege rein

- [x] Ablage der Originale mit Prüfwert
- [x] Postausgang auf iPhone und Desktop
- [x] iPhone: Foto mit mehreren Seiten, Datei, Teilen-Erweiterung
- [x] Windows: Hineinziehen aus Explorer und Outlook (Outlook nur mit nachgebauten Daten geprüft)

*Fertig, wenn offline erfasste Belege genau einmal ankommen, auch nach einem Abbruch.*

### 3. Auslesen

- [x] Warteschlange und KI-Aufruf mit Bild, mit Rückfall auf reinen Text
- [x] Texterkennung auf dem iPhone, Text aus PDFs, E-Rechnungen
- [x] Gegenprüfung mit Markierung unsicherer Werte, TSE-QR-Code, doppelte Belege

*Fertig, wenn erzeugte Testbelege stimmen und kein falscher Betrag ohne Markierung durchgeht.*

### 4. Übersicht und Bearbeiten

- [x] Liste, Belegbild und Felder auf Windows, Übersicht und Beleg auf dem iPhone
- [x] Summen und Filter
- [x] Diktat auf beiden

*Fertig, wenn Tests und Bildschirmfotos auf Windows und iPhone stimmen, hell und dunkel.*

### 5. Admin

- [x] Alle Personen, Prüfen, Rückfrage, Erstatten
- [x] Herunterladen und Zusammenstellen als PDF, ZIP und Excel
- [x] Protokoll, Aufbewahrung, nächtliche Sicherung

*Fertig, wenn eine Sicherung zurückgespielt wurde.*

### 6. Reisen

- [x] Reisen anlegen, Belege zuordnen
- [x] Sätze im In- und Ausland, Kürzungen, Abrechnung

*Fertig, wenn von Hand gerechnete Beispiele übereinstimmen.*

### 7. Verteilung

- [x] Windows-Installer mit Updates, Server-Image
- [x] Mac-App: `scripts/mac-app.sh` baut App und Disk-Image für Apple-Chips. Nur für den eigenen Mac signiert, ohne Updates und nicht veröffentlicht
- [x] Kurzanleitung für Server und Apps
- [x] TestFlight vorbereitet, aber nicht hochgeladen: [`TESTFLIGHT.de.md`](TESTFLIGHT.de.md)
- [x] Der Installer öffnet ein eigenes Setup-Fenster, das die App zeichnet: Fallende Münzen sind der Fortschritt, am Ende bilden sie die Münzreihe aus dem Icon. Jeder Merge, der die Desktop-App ändert, veröffentlicht ihre Version als Release auf GitHub
- [x] iPhone: ohne Server nutzbar, Geräte, Wiederherstellungsschlüssel, KI, Speicher und Kategorien in den Einstellungen, Kalender
- [x] iPhone: hell oder dunkel und „Über Groschen“ in den Einstellungen, Kategorien und Speicher nur zum Ansehen, Diktat als Blatt
- [x] Nur Admins legen Kategorien an, und sie legen fest, was gelöscht werden darf und wann Geräte Speicher freigeben: vom Server durchgesetzt, in der Desktop-App eingestellt, vom iPhone befolgt
- [x] Desktop: Wiederherstellungsschlüssel, KI, Speicher und Nutzung in den Einstellungen
- [ ] Desktop: Icons der Kategorien zeigen und auswählen, Kalender
- [x] Desktop: andere Schrift, mehr Platz genutzt, Listen und Sätze als Tabellen, ein ausgebauter Chat, ein Schriftzug, Windows Hello nur einmal in der Woche
- [x] App Store Connect: App angelegt, Store-Seite auf Deutsch und Englisch, Texte in [`APPSTORE.de.md`](APPSTORE.de.md). Nichts hochgeladen oder eingereicht

*Fertig, wenn Installation und Update auf einem frischen Windows durchlaufen.*

### 8. Auszahlen und Einladen

- [x] Je Person auszahlen, zurücknehmen, mit Grund ablehnen
- [x] Dem iPhone sagen, was ausgezahlt und was abgelehnt wurde
- [x] Persönliche Einladung, sechs Ziffern zum Vergleichen beim Firmencode
- [x] Eine Seite je Person mit Geld, Auszahlungen und Geräten
- [x] Verwaltungsseite des Plugins auf Personen und Server gekürzt, Spesensätze in die Desktop-App verlegt

*Fertig, wenn ein Monat vom Beleg bis zur Auszahlung in `crates/whole` durchläuft und nur Admins auszahlen und einladen können.*

### 9. Monatsabschluss

- [x] Prüfen am Stück: großer Beleg, Eingabetaste für „Geprüft“, dann der nächste, Auffälliges zuerst
- [x] Einen Monat abschließen: was noch fehlt, dann PDF und Excel mit einem Klick
- [x] Der KI Fragen zu den Belegen stellen, in der Desktop-App
- [x] Admins tragen Belege für andere ein
- [ ] Der KI auf dem iPhone Fragen stellen

*Fertig, wenn ein Admin einen Monat allein mit der Tastatur schafft.*

## Arbeitsweise

### Git

- Ein Branch mit Worktree pro Thema, Pull Request nach `main`, selbst mergen, sobald die CI grün ist. Danach Branch und Worktree löschen. Regelmäßig pushen.
- Commits mit der noreply-Adresse, ohne Claude als Co-Autor und ohne „Generated with“.
- Mit jedem neuen Stand die Version erhöhen. Auf dem iPhone steigt die Build-Nummer jedes Mal um genau eins.
- Ein neues Server-Image braucht drei Schritte in dieser Reihenfolge: mit der neuen Version in `Cargo.toml` mergen, den Tag `server-v<Version>` setzen, und erst wenn dessen CI grün ist, `plugin.json`, `mcp.json` und `compose.example.yml` in einem eigenen Pull Request darauf erhöhen. Dieser lässt `Cargo.toml` und das iPhone in Ruhe. Plattformen lesen das Plugin aus `main` und dürfen dort nie eine Version ohne Image finden; die CI prüft das.

### Sprache

- Die Oberfläche der Apps bleibt deutsch.
- Alles, was im Repo und auf GitHub steht, ist englisch: Commits, Titel und Beschreibungen von Pull Requests, Namen von Branches, Kommentare im Code, Namen in der CI, Versionshinweise.
- Jedes Dokument gibt es zweimal: `NAME.md` auf Englisch und `NAME.de.md` auf Deutsch. Wer eines ändert, ändert im selben Pull Request beide. Weichen sie voneinander ab, gilt die englische Fassung.
- `CLAUDE.md` gibt es nur auf Englisch.
- Ältere deutsche Commits auf `main` bleiben vorerst, wie sie sind, siehe [Offen](#offen).

### Öffentliches Repo

- Keine echten Belege, Firmennamen, Postadressen oder Zugänge. Keine Namen anderer eigener Projekte, auch nicht in Commits und Pull Requests. Übernommener Code wird vollständig umbenannt.
- Lokales liegt in `*.local.md`, `.env*` und `testbelege/`. Diese Dateien sind von Git ausgenommen.

### Ohne Rückfrage erlaubt

Pushen, Pull Requests öffnen und mergen, GitHub-Seite pflegen, Server-Image und Windows-Installer (als richtiges Release auf GitHub) veröffentlichen, Build-Ordner dieses Projekts leeren. Entscheidungen innerhalb dieses Plans selbst treffen und hier eintragen.

### Nicht erlaubt

TestFlight und App Store, kostenpflichtige Dienste, Änderungen an anderen Projekten, Umschreiben der Git-Historie auf `main`. Hängt ein Schritt an einer Person, kommt er unter „Offen“ und es geht mit dem nächsten weiter.

### Prüfen

- Windows wird über GitHub Actions gebaut und getestet. Jeder Pull Request an der Desktop-App legt Bildschirmfotos ab, die vor dem Mergen angesehen werden.
- iPhone: Die CI baut die App und lässt ihre Tests im Simulator laufen, in einem Pull Request nur, wenn die Änderung die App erreichen kann (`ios/affected.py`). Die Bedienung mit dem Finger läuft auf dem eigenen Mac: `ios/walk.py "iPhone 18 Pro" <Ordner>`, mit `--dark` dunkel. Nach jeder Änderung an der Oberfläche laufen lassen und die Bilder ansehen. Auf den Rechnern von GitHub (`iphone-walk.yml`) kam sie nie durch, sie sind dafür zu klein.
- `crates/whole` prüft die ganze Strecke: Beleg ohne Netz erfassen, lesen, prüfen, exportieren, erstatten.
- Was die CI nicht zeigen kann (Windows Hello, Ziehen aus Outlook, Mikrofon), kommt als kurze Liste in `docs/WINDOWS-TEST.md` und `docs/WINDOWS-TEST.de.md`.
- Getestet wird mit erzeugten Belegen und einer nachgebauten KI. Der Rechner, auf dem entwickelt wird, erreicht die echte KI nicht, und das soll er auch nicht: Den Zugang zur KI hat allein der Server. Er bekommt ihn in den Einstellungen des Plugins, die Geräte koppeln sich mit dem Code von der Verwaltungsseite. Mit echter KI wird deshalb erst nach der Installation geprüft, das Werkzeug `groschen_status` sagt, ob sie antwortet.

### Speicherplatz

- Alle Worktrees bauen in denselben `target`-Ordner. Dev-Profil mit `debug = "line-tables-only"`, Abhängigkeiten ohne Debug-Infos.
- Vor jedem Meilenstein und nach großen Builds prüfen. Über 10 GB in `target` oder unter 20 GB frei: `cargo clean`.

## Offen

Nichts davon hält den Start auf.

- [ ] Plugin auf der eigenen Plattform installieren, in seinen Einstellungen die Adresse der KI eintragen und mit dem Code von der Verwaltungsseite ein Gerät koppeln: [Kurzanleitung](GUIDE.de.md). Dann einige echte Belege aufnehmen. Mit einem echten Modell ist das Auslesen bisher nie gelaufen, und die Verwaltungsseite ist nur in einer nachgebauten Umgebung getestet.
- [x] Das Server-Image auf GitHub ist öffentlich abrufbar.
- [ ] `docs/WINDOWS-TEST.de.md` auf einem echten Windows-PC durchgehen.
- [ ] `ios/Config/Local.xcconfig` mit Team und Bundle-ID anlegen, die App mit `ios/install.sh` auf das eigene iPhone bringen und die Liste in `docs/TESTFLIGHT.de.md` durchgehen. TestFlight kommt zuletzt, hochgeladen wird nur von Hand.
- [ ] App Store Connect: Datenschutz-Angaben, Altersfreigabe und Händlerstatus für die EU bestätigen, Copyright eintragen, Bildschirmfotos dazu, Build hochladen. Vorschläge stehen in [`APPSTORE.de.md`](APPSTORE.de.md).
- [x] Bedienung der iPhone-App im Simulator auf dem eigenen Mac ausprobieren.
- [ ] Entscheiden, ob Installer und Mac-App signiert werden sollen. Das kostet jährlich; ohne warnt Windows bei der Installation.
- [ ] Eine Musterabrechnung mit Reise von einer Steuerfachkraft ansehen lassen, und die Excel-Datei einmal in echtem Excel öffnen.
- [ ] Ziel für die nächtliche Sicherung auf der Verwaltungsseite eintragen. Bis dahin wird nichts gesichert.
- [ ] Entscheiden, ob die deutschen Commit-Texte auf `main` nachträglich ins Englische umgeschrieben werden. Das schreibt die Historie um, ändert alle Commit-IDs und braucht einen erzwungenen Push; offene Branches müssten danach umgezogen werden.
- [ ] Entscheiden, ob Sicherungen verschlüsselt werden sollen. Zurzeit liegen sie lesbar am Ziel, samt dem Schlüssel des Servers. Verschlüsselt bräuchte es ein Kennwort, ohne das sich nichts zurückspielen lässt.
