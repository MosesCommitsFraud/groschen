# Texte und Angaben für App Store Connect

[English](APPSTORE.md)

Zum Kopieren. Die Zahl in Klammern ist die Höchstlänge, darunter steht die gezählte Länge. Die App gibt es nur auf Deutsch, die Store-Seite auf Deutsch und Englisch. Hier stehen die deutschen Texte, die englischen in [`APPSTORE.md`](APPSTORE.md).

## Allgemein

| Feld | Wert |
|---|---|
| Name (30) | Groschen: Spesen |
| Bundle-ID | app.groschen.ios |
| SKU | groschen-ios |
| Hauptsprache | Deutsch, dazu Englisch (UK), das der deutsche App Store englischsprachigen Nutzern zeigt |
| Kategorie | Wirtschaft, zweite: Finanzen |
| Preis | Kostenlos, keine In-App-Käufe |
| Copyright | Jahr und eigener Name |
| Datenschutz-URL | https://github.com/MosesCommitsFraud/groschen/blob/main/docs/PRIVACY.de.md |
| Support-URL | https://github.com/MosesCommitsFraud/groschen/blob/main/docs/HELP.de.md |
| Veröffentlichung | Manuell |

## Untertitel (30)

28 Zeichen.

```text
Belege per Foto an die Firma
```

## Werbetext (170)

156 Zeichen.

```text
Beleg fotografieren oder aus Mail teilen. Groschen schickt ihn an den Server deiner Firma und nirgendwohin sonst. Ohne Konto, ohne Werbung, ohne Auswertung.
```

## Stichwörter (100)

96 Zeichen.

```text
Beleg,Quittung,Reisekosten,Rechnung,Abrechnung,Auslagen,Kassenbon,Scanner,Dienstreise,Erstattung
```

## Beschreibung (4000)

2209 Zeichen.

```text
Groschen ist eine Spesen-App für Firmen, die ihre Belege auf einem eigenen Server behalten. Diesen Server betreibt deine Firma selbst. Ohne ihn sammelst du deine Ausgaben auf dem iPhone, und sie werden gesendet, sobald es gekoppelt ist. „Vorschau mit Beispielen“ in den Einstellungen zeigt die App mit erfundenen Belegen.

Verbinden
Deine Firma gibt dir einen Code, als QR-Code oder als Text. Du scannst ihn oder fügst ihn ein und gibst deinen Namen an. Ein Admin gibt dich einmal frei. Ein Konto oder ein Passwort gibt es nicht.

Belege erfassen
Über das Plus nimmst du ein Foto auf, wählst eine Datei, diktierst oder trägst eine Ausgabe ohne Beleg ein. Die Kamera findet das Papier, löst von selbst aus und nimmt auch mehrere Seiten auf. Bilder, PDFs und E-Rechnungen aus Mail, Dateien und anderen Apps kommen über „Teilen“ nach Groschen. Ohne Netz wartet der Beleg auf dem iPhone und wird später gesendet.

Auslesen
Hat deine Firma am Server eine KI eingerichtet, liest sie Händler, Datum, Betrag und Steuer aus. Das iPhone erkennt den Text auf dem Foto selbst und schickt ihn mit. Unsichere Werte sind markiert. Du kannst alles ändern, bis der Beleg geprüft ist. Ohne KI trägst du die Werte selbst ein, das Foto bleibt am Beleg. Diktat braucht ein Sprachmodell am Server.

Übersicht
Du siehst die Summe deiner Ausgaben und was davon noch offen ist. Suchen und filtern kannst du nach Status, Zeitraum, Kategorie und Reise. Hat ein Admin eine Rückfrage, meldet sich das iPhone, und du antwortest direkt am Beleg.

Reisen
Du legst eine Reise mit Beginn, Ende und Ort an und ordnest ihr Belege zu. Groschen rechnet die Verpflegungspauschale aus und zeigt, was du bekommst.

Außerdem
Ein Widget zeigt die offene Summe. Scannen und Diktieren lassen sich ins Kontrollzentrum legen. Auf Wunsch sperrt Face ID die App.

Deine Daten
Belege gehen verschlüsselt an den Server deiner Firma und an niemanden sonst. Dort sehen sie die Admins deiner Firma. Der Anbieter der App betreibt keinen Server und sieht keine Belege. Es gibt keine Werbung und keine Auswertung.

Groschen ist Open Source. Den Server und die App für Windows findest du über die Support-Seite. Die App gibt es nur für das iPhone und nur auf Deutsch.
```

## Neu in dieser Version (4000)

44 Zeichen.

```text
Die erste Version von Groschen im App Store.
```

## Hinweise für die Prüfer

Sie sind auf Englisch, für beide Sprachen dieselben, und stehen in [`APPSTORE.md`](APPSTORE.md). „Anmeldung erforderlich“ nicht ankreuzen: Es gibt keine Anmeldung.

## Angaben, die du bestätigen musst

Das sind Vorschläge. Du gibst diese Erklärungen gegenüber Apple ab, also lies sie vorher durch und ändere, was für dich nicht stimmt.

| Frage | Vorschlag | Warum |
|---|---|---|
| Datenschutz: Erfasst die App Daten? | Nein, keine Daten erfasst | Apple fragt nach dem, was der Anbieter der App und seine Partner bekommen. Das ist nichts: Belege gehen an den Server der Firma, es gibt keine Analyse-Dienste. Dasselbe steht in `PrivacyInfo.xcprivacy`. Ohne eigenes Relay sehen die öffentlichen iroh-Server IP-Adresse und Gerätekennung. Betreibst du selbst einen Server, den andere nutzen, bekommst du dort Daten als Betreiber |
| Tracking | Nein | Keine Werbung, keine Kennungen, keine fremden Dienste in der App |
| Altersfreigabe | Überall „Nein“ oder „Keine“ | Keine fremden Inhalte, kein Webzugang, keine Käufe. Rückfrage und Antwort hängen an einem Beleg und gehen nur zwischen Admin und Mitarbeiter derselben Firma. Fragt Apple nach Nachrichten zwischen Nutzern, musst du entscheiden, ob das darunter fällt |
| Verschlüsselung | Apple fragt bei jedem Build, weil `ITSAppUsesNonExemptEncryption` nicht darin steht. Vorschlag: Ja, die App nutzt Verschlüsselung, und zwar übliche Algorithmen zusätzlich zu denen von iOS | Die App verschlüsselt die Verbindung zum Server mit üblichen Verfahren (TLS 1.3), aber mit einer eigenen Bibliothek statt der von iOS. Für Frankreich kann Apple einen Nachweis verlangen, außer die App wird dort nicht angeboten. Ob eine Ausnahme greift, entscheidest du |
| Rechte an Inhalten | Keine Inhalte Dritter | Die Symbole kommen von iOS, die Bibliotheken sind frei lizenziert und stehen in der App unter Einstellungen, „Über Groschen“, „Lizenzen“. Die Belege der Vorschau sind erfunden |
| Händler in der EU (DSA) | Kein Händler, wenn du die App als Privatperson und kostenlos anbietest | Läuft das Entwicklerkonto auf eine Firma oder gehört die App zu deinem Beruf, bist du Händler. Dann zeigt Apple Anschrift, Telefon und E-Mail öffentlich |

## Was vor dem Einreichen noch fehlt

- Bildschirmfotos. Am besten mit eingeschalteter „Vorschau mit Beispielen“, dann sind nur erfundene Belege zu sehen. `ios/walk.py "iPhone 18 Pro" <Ordner>` legt welche ab. Englisch nimmt die deutschen, wenn es keine eigenen hat.
- Ein hochgeladener Build, siehe [`TESTFLIGHT.de.md`](TESTFLIGHT.de.md).
- Verlangt Apple trotz der Hinweise einen Zugang, braucht es für die Dauer der Prüfung einen erreichbaren Server mit Firmencode. Der Code kommt dann nur in App Store Connect, nie in dieses Repo.
