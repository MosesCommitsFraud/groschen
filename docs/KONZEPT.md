# Konzept

Stand: 01.01.2027. Noch nichts gebaut.

## Ziel

Foto machen oder Datei teilen, fertig. Die KI auf dem eigenen Server liest aus, was es ist, wer es ausgegeben hat, wofür und wie viel. Mitarbeiter sehen ihre Spesen, Admins sehen alle, prüfen sie und stellen sie zusammen.

- iPhone-App (SwiftUI), Desktop-App (GPUI) mit Vorrang für Windows, Server als Container.
- Oberfläche nur auf Deutsch.
- DATEV ist zurückgestellt. Steuer wird trotzdem je Satz gespeichert, damit es später ohne Umbau geht.

## Entscheidungen

| Thema | Entscheidung |
|---|---|
| Vertrauen | Der Server darf Belege lesen, weil KI und Admins sie sehen müssen. Die Übertragung ist verschlüsselt |
| Datenhaltung | Der Server hat den gültigen Stand, Geräte haben eine Kopie und einen Postausgang |
| Originale | Unveränderliche Dateien, benannt nach SHA-256. SQLite enthält nur die Daten dazu |
| KI | Jedes Modell mit OpenAI-kompatibler Schnittstelle. Leere Einstellung = das Modell, das gerade läuft |
| Zugang von unterwegs | Die Geräte sprechen nur mit dem Server, nie direkt mit der KI. Die Verbindung läuft über iroh: ausgehend, verschlüsselt, direkt oder über ein Relay. Kein VPN, kein offener Port. Der Server leitet Auslesen und Diktat an die KI im eigenen Netz weiter |
| Icons | Phosphor auf allen Plattformen, kein Lucide |

## Anmeldung

Kein Passwort. Das gekoppelte Gerät ist die Anmeldung, sein Schlüssel liegt im Schlüsselspeicher des Systems.

1. Neue Person gibt Firmencode und Namen ein.
2. Ein Admin bestätigt sie einmal, in der Desktop-App oder auf der Verwaltungsseite. Vorher sieht und sendet das Gerät nichts.
3. Weitere eigene Geräte koppelt die Person mit einem QR-Code von einem bestätigten Gerät.
4. Gerät verloren: Admin sperrt es und ordnet das neue derselben Person zu.

Der Server prüft bei jeder Anfrage, wem ein Beleg gehört. Admin-Rechte vergibt die Verwaltungsseite. Sie gelten nur in der Desktop-App, und der Admin-Bereich fragt zusätzlich nach Windows Hello oder Touch ID, sofern eingerichtet.

## Beleg

Felder: was, wer, Anlass, Händler, Datum, Brutto, Netto und Steuer je Satz, Währung, Zahlart, Kategorie, Reise, Kunde oder Projekt, Kostenstelle. Die KI schlägt alles vor, alles ist änderbar. Kategorien und Kostenstellen kommen aus Listen, die der Admin pflegt. Die Kostenstelle ist pro Person vorbelegt.

Status: `wird gelesen → offen → geprüft → erstattet`, dazu `Rückfrage` mit Text.

- **Bilder:** Das Handy erkennt den Text zusätzlich selbst und schickt ihn mit. So funktioniert es auch mit Modellen, die keine Bilder lesen.
- **PDFs:** Zuerst der enthaltene Text. Vorschaubilder erzeugt das Gerät, damit der Server klein bleibt.
- **E-Rechnungen** (ZUGFeRD, XRechnung): XML direkt lesen, ohne KI.
- **Gegenprüfung:** Summen, Steuersätze, Datum, doppelte Belege und der TSE-QR-Code deutscher Kassenbons. Unsichere Werte sind markiert, nie still geraten.
- **Diktat:** füllt Felder oder legt einen Beleg ohne Foto an.
- **Protokoll:** Jede Änderung mit Person, Zeit und altem Wert.

## Oberfläche

- **iPhone:** startet in der Übersicht mit Summe und Liste. Plus-Knopf: Foto, Datei, Diktat. Teilen-Erweiterung für Bilder, PDFs und XML aus Mail und Dateien.
- **Desktop:** Liste, Belegbild, Felder nebeneinander. Dateien hineinziehen, auch Anhänge aus Outlook. Summen nach Zeitraum, Kategorie, Reise, Projekt und Kostenstelle. Mit der Tastatur bedienbar.
- **Admin:** derselbe Aufbau mit allen Personen. Prüfen, Rückfrage, Original herunterladen. Zusammenstellung als PDF mit Summen und Belegen, als ZIP der Originale und als Excel.
- Ein gemeinsamer Satz Farben, Abstände und Schriftgrößen, hell und dunkel. Text nur, wo er gebraucht wird.

## Verwaltungsseite

Der Server lässt sich als Agent Plugin installieren und bringt eine Seite nach dem Standard MCP Apps mit: Status und KI, Personen, Geräte, Codes, Admin-Rechte, Listen, Spesensätze, Speicher. Belege selbst zeigt sie nicht.

Der Server kommt mit 512 MB Arbeitsspeicher aus. Die Daten liegen in einem benannten Volume, weil Plugin-Plattformen oft keine Ordner des Hosts zulassen. Auf der Seite lässt sich ein zweiter Ort eintragen (S3-kompatibel oder WebDAV, etwa ein NAS), an den jede Nacht gesichert wird. Buchungsbelege müssen 8 Jahre aufbewahrt werden; das Löschen ist bis dahin gesperrt.

## Reisen und Spesensätze

Reise mit Beginn, Ende und Ort. Inland: 14 € für An- und Abreisetag und ab 8 Stunden, 28 € für volle Tage, 20 € je Übernachtung ohne Beleg. Kürzung bei gestelltem Frühstück 5,60 €, bei Mittag- und Abendessen je 11,20 €. Auslandssätze aus dem BMF-Schreiben vom 22.12.2026. Sätze haben einen Gültigkeitszeitraum und sind änderbar.

## Meilensteine

1. **Gerüst:** Server, Kopplung, Rollen, Verwaltungsseite, leere Apps. *Fertig, wenn Tests belegen, dass niemand fremde Belege abrufen kann.*
2. **Belege rein:** Foto, Datei, Teilen, Hineinziehen, Postausgang. *Fertig, wenn offline erfasste Belege genau einmal ankommen, auch nach einem Abbruch.*
3. **Auslesen:** Warteschlange, KI, Gegenprüfung, E-Rechnung. *Fertig, wenn erzeugte Testbelege stimmen und kein falscher Betrag ohne Markierung durchgeht.*
4. **Desktop:** Übersicht, Bearbeiten, Summen, Diktat. *Fertig, wenn Tests und Bildschirmfotos auf Windows stimmen.*
5. **Admin:** alle Personen, Prüfen, Herunterladen, Zusammenstellen, Sicherung. *Fertig, wenn eine Sicherung zurückgespielt wurde.*
6. **Reisen:** Sätze, Kürzungen, Abrechnung. *Fertig, wenn von Hand gerechnete Beispiele übereinstimmen.*
7. **Verteilung:** Windows-Installer mit Updates, Mac-App, Image, TestFlight vorbereitet.

Später: Reisen und Sätze im Outlook-Kalender, Kunden aus dem ERP über MCP, Kilometergeld, Abgleich mit der Firmenkreditkarte, DATEV.
