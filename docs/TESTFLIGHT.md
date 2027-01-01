# iPhone-App über TestFlight verteilen

Hochgeladen wird nur von Hand. Kein Skript und keine CI macht das.

## Einmal einrichten

1. `ios/Config/Local.example.xcconfig` nach `Local.xcconfig` kopieren, Team und eigene Bundle-ID eintragen. Die Datei bleibt lokal.
2. Xcode öffnen (`cd ios && ./build-core.sh && xcodegen && open Groschen.xcodeproj`), unter „Signing & Capabilities“ prüfen, dass alle drei Targets ein Profil haben. Xcode legt dabei an:
   - App-IDs: `<Bundle-ID>`, `<Bundle-ID>.share`, `<Bundle-ID>.widget`
   - App-Gruppe: `group.<Bundle-ID>`. Ohne sie kommt Geteiltes nicht an, und das Widget bleibt leer.
3. In App Store Connect eine App mit dieser Bundle-ID anlegen, Hauptsprache Deutsch.

## Jede Version

1. Die Build-Nummer in `ios/project.yml` muss höher sein als die zuletzt hochgeladene.
2. Nach geänderten Rust-Abhängigkeiten `ios/scripts/licenses.py` ausführen.
3. `ios/release.sh` baut das Archiv und prüft, dass keine Pfade vom eigenen Mac darin stehen.
4. `open ios/build/Groschen.xcarchive`, im Organizer „Distribute App“, „TestFlight Internal Only“ oder „App Store Connect“.

## Angaben in App Store Connect

| Frage | Antwort |
|---|---|
| Verschlüsselung | Nur ausgenommene. `ITSAppUsesNonExemptEncryption` steht auf `NO`, deshalb fragt Apple nicht nach |
| Erfasste Daten | Keine. Belege gehen nur an den Server der eigenen Firma |
| Anmeldung für die Prüfung | Nicht nötig: „Ansehen ohne Server“ zeigt alles mit erfundenen Belegen |
| Zum Testen | Beleg scannen, Werte ändern, Reise anlegen, aus Mail oder Dateien teilen |

Interne Tester (bis 100, im Team) brauchen keine Prüfung durch Apple, externe schon.

## Vorher auf einem echten iPhone ausprobieren

Der Simulator hat weder Kamera noch Mikrofon.

- [ ] Kassenbon, A4-Rechnung und ein Beleg, der länger als das Bild ist: wird er gefunden, löst es von selbst aus, ist der Text scharf?
- [ ] Wenig Licht (Lampe geht an), glänzendes Papier (Hinweis), dunkler und heller Tisch
- [ ] Ecken nachziehen, Seiten sortieren
- [ ] Diktat, auch mit Kopfhörern und mit einem Anruf dazwischen
- [ ] Teilen aus Mail, Dateien, Fotos und Safari, während Groschen geschlossen ist
- [ ] Mit Firmencode verbinden, im Firmennetz und von unterwegs
- [ ] Flugmodus: Beleg aufnehmen, App schließen, Flugmodus aus. Ist er später da?
- [ ] Rückfrage im Admin-Bereich stellen: kommt die Mitteilung?
- [ ] Widget, Kontrollzentrum, Aktionstaste, Sperre mit Face ID

Mit dem Finger ist die App noch nie ganz durchgegangen worden, deshalb auch:

- [ ] Übersicht: suchen, filtern, Plus-Menü mit Foto, Datei und Diktat
- [ ] Beleg: Werte ändern, Zweifel bestätigen, Rückfrage beantworten, löschen und zurückholen, Bild vergrößern
- [ ] Reise: Mahlzeiten ankreuzen, „Ohne Übernachtung“
- [ ] Verbinden: falscher Code, weiteres Gerät, anderer Server mit noch nicht gesendeten Belegen
- [ ] Alles noch einmal dunkel, mit größter Schrift und mit VoiceOver
