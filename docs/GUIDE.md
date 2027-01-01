# Guide

[Deutsch](GUIDE.de.md)

In this order: start the server, make the first person an admin, hand out the company code.

The apps and the admin page are in German. Their labels are quoted here as they appear on screen.

## Server

The server runs as a container and needs 512 MB of memory. No open port is required, outgoing HTTPS is enough.

**With Docker Compose:** copy [`compose.example.yml`](../crates/server/compose.example.yml) to `compose.yml`, enter the address of your AI, start it.

```bash
docker compose up -d
```

```bash
docker compose exec server /usr/local/bin/groschen-server check
```

`check` queries the AI and the speech model once and says what is missing.

**As an Agent Plugin:** add this repository as a source and install “Groschen”. The admin page opens with the tool `groschen_admin`. The server has to run all the time, not only during a chat.

All settings are listed in the [plugin's description](../plugins/groschen/README.md).

### First person

1. Show the company code: on the admin page under “Personen”, or with `groschen-server company-code`.
2. Enter the code in one of the apps or scan it with the iPhone, together with your own name.
3. Confirm the person and make them an admin: on the admin page, or with `groschen-server accept <name>` and `groschen-server admin <name>`.

An admin can also accept everyone else in the desktop app under “Personen”. Only the server hands out admin rights.

### Backup

Without a target, nothing is backed up. Enter one on the admin page under “Server”: WebDAV, for example a NAS, or S3-compatible storage. The backup runs every night and keeps the last 30 states of the database.

The backup is not encrypted and also contains the server's key. Only those who may see all receipts should have access to the target.

Restoring: see the [plugin's description](../plugins/groschen/README.md#restoring-a-backup). Afterwards the devices reconnect on their own and send whatever was added since the backup.

## Windows

1. Download `Groschen-Setup-….exe` from the [releases page](https://github.com/MosesCommitsFraud/groschen/releases) and run it.
2. The installer is not signed, so Windows warns: “More info”, then “Run anyway”.
3. Enter the company code and your name. As soon as an admin has confirmed you, it carries on by itself.

This is how receipts get in: drag files or Outlook attachments into the window, paste with Ctrl+V, pick them with “Beleg”, or dictate.

## iPhone

The app is not in the App Store yet. How to build it and prepare it for TestFlight is described in [`TESTFLIGHT.md`](TESTFLIGHT.md).

The plus button offers photo, file and dictation. From Mail, Files and other apps, receipts reach Groschen through “Share”, even without a connection.

## A second device of your own

In the settings of the first device, add another one and scan the QR code there or paste the code. It is valid for ten minutes and needs no confirmation.

## Lost device

An admin removes it under “Personen”, or you do it yourself in the settings of another device of yours. If the person signs in with a new device using the company code, the admin assigns it to the existing person (“Ist schon dabei”).

## Who sees what

- Everyone sees only their own receipts.
- Admins see everyone's receipts in the desktop app under “Alle”, if they wish only after Windows Hello or Touch ID. On the iPhone they, too, see only their own.
- Whatever was read with doubt is marked and can be confirmed or changed with one click.
