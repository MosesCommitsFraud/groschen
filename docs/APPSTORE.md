# Texte und Angaben für App Store Connect

Zum Kopieren. Die Zahl in Klammern ist die Höchstlänge, darunter steht die gezählte Länge. Die App ist nur auf Deutsch, also gibt es nur diese eine Sprache.

## Allgemein

| Feld | Wert |
|---|---|
| Name (30) | Groschen: Spesen |
| Bundle-ID | app.groschen.ios |
| SKU | groschen-ios |
| Hauptsprache | Deutsch |
| Kategorie | Wirtschaft, zweite: Finanzen |
| Preis | Kostenlos, keine In-App-Käufe |
| Copyright | Jahr und eigener Name |
| Datenschutz-URL | https://github.com/MosesCommitsFraud/groschen/blob/main/docs/DATENSCHUTZ.md |
| Support-URL | https://github.com/MosesCommitsFraud/groschen/blob/main/docs/HILFE.md |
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

2173 Zeichen.

```text
Groschen ist eine Spesen-App für Firmen, die ihre Belege auf einem eigenen Server behalten. Diesen Server betreibt deine Firma selbst. Ohne ihn kannst du nichts einreichen. Ansehen kannst du die App trotzdem: „Ansehen ohne Server“ auf der ersten Seite zeigt sie mit erfundenen Belegen.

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

## Hinweise für die Prüfer (4000, Englisch)

2849 Zeichen. „Anmeldung erforderlich“ nicht ankreuzen: Es gibt keine Anmeldung.

```text
Groschen is an expense app for companies. Employees photograph receipts, and the app sends them to a server that the employee's own company runs. The server is open source and any company can run it. The app is in German only.

NO LOGIN
There is no account and no sign-in. A device is paired once with a code from the company, and an admin of that company approves it. We do not run a server for users, so there is no demo account or code we could give you.

SEEING EVERYTHING WITHOUT A SERVER
1. Start the app. On the first page tap "Ansehen ohne Server" (the third button).
2. The overview "Ausgaben" opens with made-up receipts of a made-up person. In this mode the app talks to no server.
3. Tap a receipt to see its pages and values. All values can be changed.
4. The plus button at the bottom right offers "Foto" (camera with automatic capture), "Datei", "Diktat" and "Ohne Beleg" (entry by hand). A receipt added in this mode stays at "Wird gelesen", because no server reads it. Open it and enter the amount, the date and what it was by hand. "Diktat" records and then returns a fixed sample sentence.
5. Suitcase icon at the top: trips with the meal allowance. Gear icon: settings. "Vorschau beenden" there ends this mode.
6. Share extension: share a picture or PDF from Photos, Files or Mail and choose Groschen. The file waits on the device until the app is paired. It does not show up in the preview.

WHERE DATA GOES
Receipts go only to the company's server, over an encrypted connection. If that company has set up an AI model, its server passes the receipt on to that model. We choose no AI service and receive no data. The app contains no analytics and no advertising. The connection is made with the open source library iroh. Unless the company runs a relay of its own, the public relay servers of iroh help to set it up. They cannot read what is sent.

PERMISSIONS
- Camera: photograph receipts and scan the pairing code.
- Microphone: dictation only. The recording goes to the company's server, which turns it into text and does not keep it.
- Face ID: optional lock for the app, switched on in the settings.
- Notifications: tell the employee that an admin has a question about a receipt. The iPhone notices this itself when it talks to the server. No push service is used.
- Background fetch and processing: send receipts that were taken offline, and look for questions from an admin.
- The photo picker and the file picker are the system's own and need no permission.

OTHER
- The share extension accepts pictures, PDFs and XML invoices.
- The widget shows the open sum. Two controls for Control Center open the camera or dictation.
- The link scheme "groschen:" only carries a pairing code. The app always asks before it pairs.
- The app is free. Pairing codes connect a device to a company's server and unlock no paid content.
```

## Angaben, die du bestätigen musst

Das sind Vorschläge. Du gibst diese Erklärungen gegenüber Apple ab, also lies sie vorher durch und ändere, was für dich nicht stimmt.

| Frage | Vorschlag | Warum |
|---|---|---|
| Datenschutz: Erfasst die App Daten? | Nein, keine Daten erfasst | Apple fragt nach dem, was der Anbieter der App und seine Partner bekommen. Das ist nichts: Belege gehen an den Server der Firma, es gibt keine Analyse-Dienste. Dasselbe steht in `PrivacyInfo.xcprivacy`. Ohne eigenes Relay sehen die öffentlichen iroh-Server IP-Adresse und Gerätekennung. Betreibst du selbst einen Server, den andere nutzen, bekommst du dort Daten als Betreiber |
| Tracking | Nein | Keine Werbung, keine Kennungen, keine fremden Dienste in der App |
| Altersfreigabe | Überall „Nein“ oder „Keine“ | Keine fremden Inhalte, kein Webzugang, keine Käufe. Rückfrage und Antwort hängen an einem Beleg und gehen nur zwischen Admin und Mitarbeiter derselben Firma. Fragt Apple nach Nachrichten zwischen Nutzern, musst du entscheiden, ob das darunter fällt |
| Verschlüsselung | So lassen: Im Build steht `ITSAppUsesNonExemptEncryption` auf `NO`, deshalb fragt Apple beim Hochladen nicht | Damit erklärst du, dass die App nur ausgenommene Verschlüsselung nutzt. Sie verschlüsselt die Verbindung zum Server mit üblichen Verfahren (TLS 1.3), aber mit einer eigenen Bibliothek statt der von iOS. Siehst du das strenger, stell den Schlüssel auf `YES` und wähle „übliche Algorithmen zusätzlich zu denen von iOS“. Für Frankreich kann Apple dann einen Nachweis verlangen |
| Rechte an Inhalten | Keine Inhalte Dritter | Die Symbole kommen von iOS, die Bibliotheken sind frei lizenziert und stehen in der App unter Einstellungen, „Lizenzen“. Die Belege der Vorschau sind erfunden |
| Händler in der EU (DSA) | Kein Händler, wenn du die App als Privatperson und kostenlos anbietest | Läuft das Entwicklerkonto auf eine Firma oder gehört die App zu deinem Beruf, bist du Händler. Dann zeigt Apple Anschrift, Telefon und E-Mail öffentlich |

## Was vor dem Einreichen noch fehlt

- Bildschirmfotos. Am besten aus „Ansehen ohne Server“, dann sind nur erfundene Belege zu sehen. `ios/walk.py "iPhone 18 Pro" <Ordner>` legt welche ab.
- Ein hochgeladener Build, siehe [`TESTFLIGHT.md`](TESTFLIGHT.md).
- Verlangt Apple trotz der Hinweise einen Zugang, braucht es für die Dauer der Prüfung einen erreichbaren Server mit Firmencode. Der Code kommt dann nur in App Store Connect, nie in dieses Repo.
