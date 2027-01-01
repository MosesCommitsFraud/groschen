# Kurzanleitung

Reihenfolge: Server starten, erste Person zum Admin machen, Firmencode verteilen.

## Server

Der Server läuft als Container und braucht 512 MB Arbeitsspeicher. Ein offener Port ist nicht nötig, ausgehendes HTTPS genügt.

**Mit Docker Compose:** [`compose.example.yml`](../crates/server/compose.example.yml) als `compose.yml` kopieren, die Adresse der KI eintragen, starten.

```bash
docker compose up -d
```

```bash
docker compose exec server /usr/local/bin/groschen-server check
```

`check` fragt KI und Sprachmodell einmal ab und sagt, was fehlt.

**Als Agent Plugin:** Dieses Repository als Quelle eintragen und „Groschen“ installieren. Die Verwaltungsseite öffnet sich mit dem Werkzeug `groschen_admin`. Der Server muss dauerhaft laufen, nicht nur während eines Chats.

Alle Einstellungen stehen in der [Beschreibung des Plugins](../plugins/groschen/README.md).

### Erste Person

1. Firmencode anzeigen: auf der Verwaltungsseite unter „Personen“, oder mit `groschen-server company-code`.
2. Den Code in einer der Apps eingeben oder mit dem iPhone scannen, dazu den eigenen Namen.
3. Die Person bestätigen und ihr Admin-Rechte geben: auf der Verwaltungsseite, oder mit `groschen-server accept <Name>` und `groschen-server admin <Name>`.

Alle weiteren Personen kann ein Admin auch in der Desktop-App unter „Personen“ aufnehmen. Admin-Rechte vergibt nur der Server.

### Sicherung

Ohne Ziel wird nichts gesichert. Auf der Verwaltungsseite unter „Server“ ein Ziel eintragen: WebDAV, etwa ein NAS, oder ein S3-kompatibler Speicher. Gesichert wird jede Nacht, die letzten 30 Stände der Datenbank bleiben erhalten.

Die Sicherung ist nicht verschlüsselt und enthält auch den Schlüssel des Servers. Das Ziel sollte nur für die zugänglich sein, die alle Belege sehen dürfen.

Zurückspielen: siehe [Beschreibung des Plugins](../plugins/groschen/README.md#sicherung-zurückspielen). Die Geräte verbinden sich danach von selbst wieder und schicken nach, was seit der Sicherung dazukam.

## Windows

1. `Groschen-Setup-….exe` von der [Seite mit den Versionen](https://github.com/MosesCommitsFraud/groschen/releases) laden und starten.
2. Der Installer ist nicht signiert. Windows warnt deshalb: „Weitere Informationen“, dann „Trotzdem ausführen“.
3. Es öffnet sich das Fenster „Groschen Setup“. Es zeigt den Ordner, in den installiert wird, „Ändern“ wählt einen anderen. Wer keine Verknüpfung auf dem Desktop will, nimmt den Haken heraus. Dann „Installieren“.
4. Am Ende „Öffnen“.
5. Firmencode und Namen eingeben. Sobald ein Admin bestätigt hat, geht es von selbst weiter.

Installiert wird nur für das eigene Windows-Konto, Adminrechte braucht es nicht. Ist schon eine ältere Version da, steht im Fenster „Aktualisieren“, und der Ordner bleibt derselbe. Neue Versionen lädt die App sonst selbst und zeigt oben „Aktualisieren“.

Entfernen lässt sich Groschen in den Windows-Einstellungen unter den installierten Apps. Dabei fragt es, ob auch die Belege auf dem Computer gelöscht werden sollen. Auf dem Server bleiben sie.

Belege kommen so hinein: Dateien oder Outlook-Anhänge ins Fenster ziehen, mit Strg+V einfügen, über „Beleg“ auswählen oder diktieren.

## iPhone

Die App gibt es noch nicht im App Store. Wie sie sich bauen und für TestFlight vorbereiten lässt, steht in [`TESTFLIGHT.md`](TESTFLIGHT.md). Erste Schritte und was zu tun ist, wenn nichts ankommt, stehen in der [Hilfe](HILFE.md).

Der Plus-Knopf bietet Foto, Datei und Diktat. Aus Mail, Dateien und anderen Apps kommen Belege über „Teilen“ nach Groschen, auch ohne Netz.

## Ein zweites eigenes Gerät

In den Einstellungen des ersten Geräts ein weiteres hinzufügen und den QR-Code dort scannen oder den Code einfügen. Er gilt zehn Minuten und braucht keine Bestätigung.

## Gerät verloren

Ein Admin entfernt es unter „Personen“, oder man selbst in den Einstellungen eines anderen eigenen Geräts. Meldet sich die Person mit einem neuen Gerät über den Firmencode an, ordnet der Admin es der vorhandenen Person zu („Ist schon dabei“).

## Wer sieht was

- Jeder sieht nur die eigenen Belege.
- Admins sehen in der Desktop-App unter „Alle“ die Belege aller Personen, auf Wunsch erst nach Windows Hello oder Touch ID. Auf dem iPhone sehen auch sie nur die eigenen.
- Was unsicher gelesen wurde, ist markiert und lässt sich mit einem Klick bestätigen oder ändern.
