# Groschen

[English](README.md)

Startet den Groschen-Server in einem eigenen Container. Er muss dauerhaft laufen, nicht nur während eines Chats: Die Geräte verbinden sich mit ihm, nicht mit der Plattform. Belege laufen nie über MCP.

Die Verwaltung öffnet sich mit dem Werkzeug `groschen_admin`. Dort steht der Firmencode, mit dem sich alle anmelden. Die erste Person wird dort bestätigt und zum Admin gemacht. Belege, Kostenstellen, Listen und Spesensätze verwalten Admins in der Desktop-App.

| Einstellung | Bedeutung |
|---|---|
| `AI_BASE_URL` | OpenAI-kompatibler Server, z. B. `http://ki-server.example:8000/v1`. Leer = es geht ohne KI: Belege werden von Hand ausgefüllt, E-Rechnungen trotzdem gelesen |
| `AI_MODEL` | Modell, das Bilder versteht. Leer = das erste, das der Server nennt |
| `AI_API_KEY` | Nur wenn der Server einen verlangt |
| `AI_SCHEMA_IN_PROMPT` | `on`, wenn der Server `response_format` ignoriert |
| `AI_CA_CERT` | Zertifikat der eigenen ausstellenden Stelle als PEM-Text, für KI und Sicherung |
| `DICTATION_BASE_URL` | Sprachmodell (`/v1/audio/transcriptions`). Leer = kein Diktat |
| `DICTATION_MODEL`, `DICTATION_API_KEY` | Wie bei der KI |
| `RELAY_URL` | Eigenes Relay. Leer = öffentliche iroh-Relays, `off` = nur im selben Netz, der Container braucht dann das Netz des Hosts (`--network host`) |
| `READING_AT_ONCE` | So viele Belege werden gleichzeitig gelesen. Leer = 1 |
| `EXCHANGE_RATES` | `off` = keine Wechselkurse der Europäischen Zentralbank abrufen |
| `GROSCHEN_ADMIN_TOOLS` | `off` blendet die Verwaltung aus |
| `BACKUP_KIND`, `BACKUP_URL`, `BACKUP_USER`, `BACKUP_SECRET` | Nächtliche Sicherung auf `webdav` oder `s3`. Geht auch in der Verwaltung |
| `BACKUP_BUCKET`, `BACKUP_REGION`, `BACKUP_FOLDER` | Nur für S3 |

## Sicherung zurückspielen

Der Server darf dabei nicht laufen, und die `BACKUP_`-Einstellungen müssen in der Shell gesetzt sein, die den Befehl startet. Das Volume heißt beim Plugin `groschen`, mit Compose `<Ordner>_data`:

```
docker run --rm -v groschen:/data -e BACKUP_KIND -e BACKUP_URL -e BACKUP_USER -e BACKUP_SECRET -e BACKUP_BUCKET -e BACKUP_REGION -e BACKUP_FOLDER -e AI_CA_CERT ghcr.io/mosescommitsfraud/groschen:<version> restore
```

Ohne Datum kommt der neueste Stand zurück. Liegen schon Daten da, legt `--replace` sie beiseite. Die Geräte verbinden sich danach von selbst wieder.
