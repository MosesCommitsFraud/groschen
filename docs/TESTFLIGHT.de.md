# iPhone-App über TestFlight verteilen

[English](TESTFLIGHT.md)

Hochgeladen wird nur von Hand. Kein Skript und keine CI macht das.

## Einmal einrichten

1. `ios/Config/Local.example.xcconfig` nach `Local.xcconfig` kopieren, Team und eigene Bundle-ID eintragen. Die Datei bleibt lokal.
2. In Xcode unter Einstellungen, Accounts mit dem Apple-Konto des Teams angemeldet sein. `ios/release.sh` lässt Xcode beim ersten Mal anlegen:
   - App-IDs: `<Bundle-ID>`, `<Bundle-ID>.share`, `<Bundle-ID>.widget`
   - App-Gruppe: `group.<Bundle-ID>`. Ohne sie kommt Geteiltes nicht an, und das Widget bleibt leer.
3. Die App „Groschen: Spesen“ mit der Bundle-ID `app.groschen.ios` gibt es in App Store Connect schon, Hauptsprache Deutsch. Wer für ein eigenes Team baut, legt dort eine mit seiner Bundle-ID an.

## Jede Version

1. Die Build-Nummer in `ios/project.yml` muss höher sein als die zuletzt hochgeladene.
2. Nach geänderten Rust-Abhängigkeiten `ios/scripts/licenses.py` ausführen.
3. `ios/release.sh` baut das Archiv und prüft, dass keine Pfade vom eigenen Mac darin stehen.
4. `open ios/build/Groschen.xcarchive`, im Organizer „Distribute App“, „TestFlight Internal Only“ oder „App Store Connect“.

## Angaben in App Store Connect

| Frage | Antwort |
|---|---|
| Verschlüsselung | Fragt Apple bei jedem Build. Die App verschlüsselt die Verbindung zum Server mit üblichen Verfahren (TLS 1.3), aber mit einer eigenen Bibliothek zusätzlich zu der von iOS. Die Antwort ist eine Erklärung gegenüber Apple und gehört zu dem, dem die App gehört. Steht sie fest, kommt sie als `ITSAppUsesNonExemptEncryption` in `ios/project.yml` |
| Erfasste Daten | Keine. Belege gehen nur an den Server der eigenen Firma |
| Anmeldung für die Prüfung | Nicht nötig: „Vorschau mit Beispielen“ in den Einstellungen zeigt alles mit erfundenen Belegen |
| Zum Testen | Beleg scannen, Werte ändern, Reise anlegen, aus Mail oder Dateien teilen |

Die Texte der Store-Seite, die Hinweise für die Prüfer und Vorschläge für Apples Fragen stehen in [`APPSTORE.de.md`](APPSTORE.de.md).

Interne Tester (bis 100, im Team) brauchen keine Prüfung durch Apple, externe schon.

## Vorher auf einem echten iPhone ausprobieren

`ios/install.sh` bringt die App ohne TestFlight auf ein angeschlossenes iPhone. Der Simulator hat weder Kamera noch Mikrofon.

- [ ] Kassenbon, A4-Rechnung und ein Beleg, der länger als das Bild ist: wird er gefunden, löst es von selbst aus, ist der Text scharf?
- [ ] Wenig Licht (Lampe geht an), glänzendes Papier (Hinweis), dunkler und heller Tisch
- [ ] Ecken nachziehen, Seiten sortieren
- [ ] Diktat, auch mit Kopfhörern und mit einem Anruf dazwischen
- [ ] Teilen aus Mail, Dateien, Fotos und Safari, während Groschen geschlossen ist
- [ ] Mit Firmencode verbinden, im Firmennetz und von unterwegs
- [ ] Flugmodus: Beleg aufnehmen, App schließen, Flugmodus aus. Ist er später da?
- [ ] Rückfrage im Admin-Bereich stellen: kommt die Mitteilung?
- [ ] Widget, Kontrollzentrum, Aktionstaste, Sperre mit Face ID

Übersicht, Beleg, Reise, Plus-Menü und Verbinden sind im Simulator durchbedient, hell, dunkel und mit größter Schrift (`ios/walk.py`). Dort nicht zu prüfen:

- [ ] Alles einmal mit VoiceOver
- [ ] Mit einem echten zweiten Gerät verbinden, auch zu einem anderen Server mit noch nicht gesendeten Belegen
