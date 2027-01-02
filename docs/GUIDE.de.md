# Kurzanleitung

[English](GUIDE.md)

Reihenfolge: Plugin installieren, Code von der Verwaltungsseite holen, Apps installieren und mit dem Code koppeln.

Die Apps brauchen keine Adresse und keinen Zugang zur KI. Sie kennen nur den Code. Die KI fragt allein der Server, und der steht dort, wo er sie erreicht.

## Server

Der Server läuft als Container und braucht 512 MB Arbeitsspeicher. Ein offener Port ist nicht nötig, ausgehendes HTTPS genügt.

**Als Agent Plugin:**

1. In der Plattform dieses Repository als Quelle für Plugins eintragen: `https://github.com/MosesCommitsFraud/groschen`.
2. „Groschen“ installieren.
3. `AI_BASE_URL` eintragen, die Adresse der KI, wie der Container sie erreicht. `localhost` meint dort den Container selbst. Das Plugin erwartet seine Einstellungen als Umgebungsvariablen des MCP-Servers; wo die Plattform sie abfragt, ist ihre Sache. Alles andere kann leer bleiben, auch diese: dann werden Belege von Hand ausgefüllt. Alle Einstellungen stehen in der [Beschreibung des Plugins](../plugins/groschen/README.de.md).
4. Das Werkzeug `groschen_status` sagt, ob Server, KI und Sprachmodell antworten. `groschen_admin` öffnet die Verwaltungsseite. Der Firmencode steht dort unter „Personen“ ganz unten, hinter „Anzeigen“.

Die Plattform muss den Container dauerhaft laufen lassen, nicht nur während eines Chats: Die Geräte verbinden sich mit ihm, nicht mit der Plattform. Kennt sie nur MCP-Server, trägst du den Befehl aus [`mcp.json`](../plugins/groschen/mcp.json) von Hand ein, mit der Adresse gleich darin: `-e AI_BASE_URL=http://…`.

Zeigt die Plattform keine Seiten nach dem Standard MCP Apps, geht alles auch über Befehle. Der Server muss dazu einmal gelaufen sein:

```bash
docker run --rm -v groschen:/data ghcr.io/mosescommitsfraud/groschen:<version> company-code
```

Genauso `accept <Name>`, `admin <Name>` und `people`.

**Mit Docker Compose:** [`compose.example.yml`](../crates/server/compose.example.yml) als `compose.yml` kopieren, die Adresse der KI eintragen, starten.

```bash
docker compose up -d
```

```bash
docker compose exec server /usr/local/bin/groschen-server check
```

`check` fragt KI und Sprachmodell einmal ab und sagt, was fehlt. Eine Verwaltungsseite gibt es mit Compose nicht: Den Code zeigt `docker compose exec server /usr/local/bin/groschen-server company-code`, die Sicherung wird mit den `BACKUP_`-Einstellungen eingetragen.

### Erste Person

1. Firmencode anzeigen: auf der Verwaltungsseite unter „Personen“, oder mit `groschen-server company-code`.
2. Den Code in der Desktop-App eingeben, am iPhone scannen oder aus der Zwischenablage einfügen, dazu den eigenen Namen.
3. Die Person bestätigen und ihr Admin-Rechte geben: auf der Verwaltungsseite, oder mit `groschen-server accept <Name>` und `groschen-server admin <Name>`. Auf der Seite: „Bestätigen“, dann die Person öffnen, unter „Rolle“ „Admin“ wählen und speichern.

Admin-Rechte vergibt nur der Server.

### Alle weiteren

Ein Admin nimmt sie in der Desktop-App unter „Personen“, „Einladen“ auf:

- **Mit Namen.** Groschen zeigt einen Code nur für diese Person, zum Scannen oder Verschicken. Er gilt einmal und sieben Tage lang, und wer ihn benutzt, ist sofort dabei. Verschick ihn wie einen Schlüssel: Er lässt hinein, wer ihn hat.
- **Mit dem Firmencode** („Firmencode zeigen“), für viele auf einmal. Jeder gibt seinen Namen selbst ein und erscheint unter „Personen“. Vergleich die sechs Ziffern dort mit denen auf dem Bildschirm der Person, bevor du sie hereinlässt.

Ist der Firmencode in falsche Hände geraten, erneuere ihn auf der Verwaltungsseite. Allein damit kommt niemand hinein.

### Sicherung

Ohne Ziel wird nichts gesichert. Auf der Verwaltungsseite unter „Server“ ein Ziel eintragen: WebDAV, etwa ein NAS, oder ein S3-kompatibler Speicher. Gesichert wird jede Nacht, die letzten 30 Stände der Datenbank bleiben erhalten.

Die Sicherung ist nicht verschlüsselt und enthält auch den Schlüssel des Servers. Das Ziel sollte nur für die zugänglich sein, die alle Belege sehen dürfen.

Zurückspielen: siehe [Beschreibung des Plugins](../plugins/groschen/README.de.md#sicherung-zurückspielen). Die Geräte verbinden sich danach von selbst wieder und schicken nach, was seit der Sicherung dazukam.

## Windows

1. `Groschen-Setup-….exe` aus dem [neuesten Release](https://github.com/MosesCommitsFraud/groschen/releases/latest) laden und starten.
2. Der Installer ist nicht signiert. Windows warnt deshalb: „Weitere Informationen“, dann „Trotzdem ausführen“.
3. Es öffnet sich das Fenster „Groschen Setup“. Es zeigt den Ordner, in den installiert wird, „Ändern“ wählt einen anderen. Wer keine Verknüpfung auf dem Desktop will, nimmt den Haken heraus. Dann „Installieren“.
4. Am Ende „Öffnen“.
5. Firmencode und Namen eingeben. Sobald ein Admin bestätigt hat, geht es von selbst weiter.

Installiert wird nur für das eigene Windows-Konto, Adminrechte braucht es nicht. Ist schon eine ältere Version da, steht im Fenster „Aktualisieren“, und der Ordner bleibt derselbe. Neue Versionen lädt die App sonst selbst und zeigt oben „Aktualisieren“.

Entfernen lässt sich Groschen in den Windows-Einstellungen unter den installierten Apps. Dabei fragt es, ob auch die Belege auf dem Computer gelöscht werden sollen. Auf dem Server bleiben sie.

Belege kommen so hinein: Dateien oder Outlook-Anhänge ins Fenster ziehen, mit Strg+V einfügen, über „Neuer Beleg“ (Strg+N) auswählen oder diktieren.

## Mac

Noch nicht zum Herunterladen. Aus dem Repository, mit [Rust](https://rustup.rs): `scripts/mac-app.sh` baut `Groschen.app` und ein Disk-Image nach `target/mac`, für den Prozessor dieses Macs. Die App ist nur für diesen Rechner signiert; auf einem anderen Mac muss sie einmal in den Systemeinstellungen erlaubt werden.

## iPhone

Die App gibt es noch nicht im App Store. Bis dahin kommt sie von einem Mac auf das eigene iPhone (iOS 26.1 oder neuer).

Der Mac braucht Xcode mit dem eigenen Apple-Konto (Xcode, Einstellungen, Accounts), [Rust](https://rustup.rs) und XcodeGen:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

```bash
brew install xcodegen
```

1. `ios/Config/Local.example.xcconfig` nach `Local.xcconfig` kopieren, das eigene Team und eine eigene Bundle-ID eintragen. Die Team-ID hat zehn Zeichen; bei einem bezahlten Konto steht sie im Entwicklerkonto unter „Mitgliedschaft“.
2. Das iPhone anschließen und entsperren. Der Entwicklermodus muss an sein (Einstellungen, Datenschutz & Sicherheit).
3. `ios/install.sh` baut die App, installiert und startet sie. Bei mehreren iPhones den Namen dazu, `ios/install.sh --list` nennt sie.
4. Firmencode scannen oder aus der Zwischenablage einfügen, dazu den Namen.

Auf einem echten iPhone ist dieser Weg noch nicht ausprobiert. Mit einem kostenlosen Apple-Konto läuft eine App sieben Tage, dann `ios/install.sh` noch einmal, und beim ersten Start muss auf dem iPhone dem Entwickler vertraut werden (Einstellungen, Allgemein, VPN & Geräteverwaltung). Ob ein kostenloses Konto alles anlegen darf, was die App braucht (eine gemeinsame Gruppe für App, Teilen und Widget), ist nicht geprüft. Eine Bundle-ID, die ein Team einmal angemeldet hat, ist für jedes andere vergeben: für TestFlight später dasselbe Team nehmen oder eine andere ID.

TestFlight kommt danach: [`TESTFLIGHT.de.md`](TESTFLIGHT.de.md).

Erste Schritte und was zu tun ist, wenn nichts ankommt, stehen in der [Hilfe](HELP.de.md).

Der Plus-Knopf bietet Foto, Datei und Diktat. Aus Mail, Dateien und anderen Apps kommen Belege über „Teilen“ nach Groschen, auch ohne Netz.

## Ein zweites eigenes Gerät

In den Einstellungen des ersten Geräts ein weiteres hinzufügen und den QR-Code dort scannen oder den Code einfügen. Er gilt zehn Minuten und braucht keine Bestätigung.

## Auszahlen

Groschen bewegt kein Geld. Sobald „Alle“ eingeschaltet ist, zeigt die Desktop-App einem Admin unter „Auszahlen“, wer für alles Geprüfte wie viel bekommt. Überweis das Geld wie immer und drück dann „Ausgezahlt“. Was warten soll, lässt sich vorher weglassen. Die Person sieht es in der App, und ihr iPhone meldet es. Ein Versehen lässt sich in der Auszahlung zurücknehmen.

Was nicht erstattet wird, bekommt „Ablehnen“ und einen Grund, den die Person sieht.

Wer seine Belege nicht selbst einträgt: Unter „Neuer Beleg“ wählt ein Admin, wessen Beleg es ist.

## Monat abschließen

„Monatsabschluss“ in der Desktop-App zeigt einem Admin, was in einem Monat noch fehlt. Ein Klick führt dorthin. „PDF und Excel speichern“ schreibt danach beide Dateien in einen Ordner.

## Was andere löschen dürfen

In der Desktop-App legen Admins in den Einstellungen unter „Verwaltung“ bei „Löschen und Speicher“ fest, welche eigenen Belege jemand löschen darf, ob alles Eigene auf einmal gelöscht werden darf und nach welcher Zeit Geräte Bilder freigeben, die auf dem Server liegen. Anfangs darf gelöscht werden, was offen ist, und die Geräte geben nichts frei. Änderungen kommen von selbst auf alle Geräte.

## Die KI fragen

Hat der Server eine KI, beantwortet „Fragen“ in der Desktop-App Fragen zu den Belegen, etwa wer noch auf Geld wartet. Sie liest nur. Beträge können falsch sein: Was in keinem Beleg steht, wird gemeldet, und genannte Belege öffnen sich mit einem Klick.

## Gerät verloren

Ein Admin entfernt es unter „Personen“, oder man selbst in den Einstellungen eines anderen eigenen Geräts. Für das neue Gerät öffnet der Admin die Person und wählt „Neuer Code“: Damit gehört es sofort derselben Person. Meldet sie sich stattdessen über den Firmencode an, ordnet der Admin es der vorhandenen Person zu („Ist schon dabei“). Wer einen Wiederherstellungsschlüssel erstellt hat (Einstellungen, auf dem iPhone „Geräte“, auf dem Computer „Zugang“), fügt ihn statt eines Codes ein und braucht keinen Admin.

## Wer sieht was

- Jeder sieht nur die eigenen Belege.
- Admins sehen in der Desktop-App unter „Alle“ die Belege aller Personen, auf Wunsch erst nach Windows Hello oder Touch ID, danach wird eine Woche lang nicht gefragt. Auf dem iPhone sehen auch sie nur die eigenen.
- Was unsicher gelesen wurde, ist markiert und lässt sich mit einem Klick bestätigen oder ändern.
