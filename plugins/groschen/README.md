# Groschen

[Deutsch](README.de.md)

Starts the Groschen server in a container of its own. It has to run all the time, not only during a chat: the devices connect to it, not to the platform. Receipts never pass through MCP.

The admin page opens with the tool `groschen_admin`. It shows the company code everyone signs in with. The first person is confirmed there and made an admin. Receipts, cost centers, lists and per diem rates are managed by admins in the desktop app.

| Setting | Meaning |
|---|---|
| `AI_BASE_URL` | OpenAI-compatible server, e.g. `http://ki-server.example:8000/v1`. Empty = it works without AI: receipts are filled in by hand, e-invoices are still read |
| `AI_MODEL` | A model that understands images. Empty = the first one the server lists |
| `AI_API_KEY` | Only if the server asks for one |
| `AI_SCHEMA_IN_PROMPT` | `on` if the server ignores `response_format` |
| `AI_CA_CERT` | Certificate of your own certificate authority as PEM text, for AI and backup |
| `DICTATION_BASE_URL` | Speech model (`/v1/audio/transcriptions`). Empty = no dictation |
| `DICTATION_MODEL`, `DICTATION_API_KEY` | As for the AI |
| `RELAY_URL` | Your own relay. Empty = public iroh relays, `off` = same network only, the container then needs the host's network (`--network host`) |
| `READING_AT_ONCE` | How many receipts are read at the same time. Empty = 1 |
| `EXCHANGE_RATES` | `off` = do not fetch exchange rates from the European Central Bank |
| `GROSCHEN_ADMIN_TOOLS` | `off` hides the admin page |
| `BACKUP_KIND`, `BACKUP_URL`, `BACKUP_USER`, `BACKUP_SECRET` | Nightly backup to `webdav` or `s3`. Can also be set on the admin page |
| `BACKUP_BUCKET`, `BACKUP_REGION`, `BACKUP_FOLDER` | For S3 only |

## Restoring a backup

The server must not be running, and the `BACKUP_` settings have to be set in the shell that starts the command. The volume is called `groschen` with the plugin and `<folder>_data` with Compose:

```
docker run --rm -v groschen:/data -e BACKUP_KIND -e BACKUP_URL -e BACKUP_USER -e BACKUP_SECRET -e BACKUP_BUCKET -e BACKUP_REGION -e BACKUP_FOLDER -e AI_CA_CERT ghcr.io/mosescommitsfraud/groschen:<version> restore
```

Without a date, the latest state comes back. If data is already there, `--replace` moves it aside. Afterwards the devices reconnect on their own.
