# iPhone-App über TestFlight verteilen

Hochgeladen wird nur von Hand. Kein Skript und keine CI macht das.

## Einmal einrichten

1. `ios/Config/Local.example.xcconfig` nach `Local.xcconfig` kopieren, Team und die Bundle-ID `app.groschen.ios` eintragen. Die Datei bleibt lokal.
2. Xcode öffnen (`cd ios && ./build-core.sh && xcodegen && open Groschen.xcodeproj`), unter „Signing & Capabilities“ prüfen, dass alle drei Targets ein Profil haben. Xcode legt dabei an:
   - App-IDs: `<Bundle-ID>`, `<Bundle-ID>.share`, `<Bundle-ID>.widget`
   - App-Gruppe: `group.<Bundle-ID>`. Ohne sie kommt Geteiltes nicht an, und das Widget bleibt leer.
3. In App Store Connect ist die App angelegt: „Groschen: Spesen“, Bundle-ID `app.groschen.ios`, Hauptsprache Deutsch. Die Texte dazu stehen in [`APPSTORE.md`](APPSTORE.md).

## Jede Version

1. Die Build-Nummer in `ios/project.yml` muss höher sein als die zuletzt hochgeladene.
2. Nach geänderten Rust-Abhängigkeiten `ios/scripts/licenses.py` ausführen.
3. `ios/release.sh` baut das Archiv und prüft, dass keine Pfade vom eigenen Mac darin stehen.
4. `open ios/build/Groschen.xcarchive`, im Organizer „Distribute App“, „TestFlight Internal Only“ oder „App Store Connect“.

## Angaben in App Store Connect

Texte, Hinweise für die Prüfer und Vorschläge für Apples Fragen stehen in [`APPSTORE.md`](APPSTORE.md). Eine Anmeldung für die Prüfung ist nicht nötig: „Ansehen ohne Server“ zeigt alles mit erfundenen Belegen.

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
