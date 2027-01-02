# Guide

[Deutsch](GUIDE.de.md)

In this order: install the plugin, get the code from the admin page, install the apps and pair them with the code.

The apps need neither an address nor credentials for the AI. They only know the code. Only the server talks to the AI, and it runs where it can reach it.

The apps and the admin page are in German. Their labels are quoted here as they appear on screen.

## Server

The server runs as a container and needs 512 MB of memory. No open port is required, outgoing HTTPS is enough.

**As an Agent Plugin:**

1. Add this repository as a plugin source in your platform: `https://github.com/MosesCommitsFraud/groschen`.
2. Install “Groschen”.
3. Enter `AI_BASE_URL`, the address of the AI as the container reaches it. There, `localhost` means the container itself. The plugin expects its settings as environment variables of the MCP server; where the platform asks for them is up to the platform. Everything else can stay empty, this one too: receipts are then filled in by hand. All settings are listed in the [plugin's description](../plugins/groschen/README.md).
4. The tool `groschen_status` says whether server, AI and speech model answer. `groschen_admin` opens the admin page. The company code is there under “Personen” at the very bottom, behind “Anzeigen”.

The platform has to keep the container running all the time, not only during a chat: the devices connect to it, not to the platform. If it only knows MCP servers, enter the command from [`mcp.json`](../plugins/groschen/mcp.json) by hand, with the address right in it: `-e AI_BASE_URL=http://…`.

If the platform does not show pages following the MCP Apps standard, everything also works with commands. The server must have run once before:

```bash
docker run --rm -v groschen:/data ghcr.io/mosescommitsfraud/groschen:<version> company-code
```

`accept <name>`, `admin <name>` and `people` work the same way.

**With Docker Compose:** copy [`compose.example.yml`](../crates/server/compose.example.yml) to `compose.yml`, enter the address of your AI, start it.

```bash
docker compose up -d
```

```bash
docker compose exec server /usr/local/bin/groschen-server check
```

`check` queries the AI and the speech model once and says what is missing. There is no admin page with Compose: `docker compose exec server /usr/local/bin/groschen-server company-code` shows the code, and the backup is set up with the `BACKUP_` settings.

### First person

1. Show the company code: on the admin page under “Personen”, or with `groschen-server company-code`.
2. Enter the code in the desktop app, or scan it or paste it from the clipboard on the iPhone, together with your own name.
3. Confirm the person and make them an admin: on the admin page, or with `groschen-server accept <name>` and `groschen-server admin <name>`. On the page: “Bestätigen”, then open the person, choose “Admin” under “Rolle” and save.

Only the server hands out admin rights.

### Everybody else

An admin adds them in the desktop app under “Personen”, “Einladen”:

- **By name.** Groschen shows a code for this person only, to scan or to send. It works once and for seven days, and whoever uses it is in at once. Send it the way you would send a key: it lets in whoever has it.
- **With the company code** (“Firmencode zeigen”), for many at once. Everybody enters their own name and appears under “Personen”. Compare the six digits there with those on the other person's screen before you let them in.

If the company code got into the wrong hands, renew it on the admin page. Nobody gets in with it alone.

### Backup

Without a target, nothing is backed up. Enter one on the admin page under “Server”: WebDAV, for example a NAS, or S3-compatible storage. The backup runs every night and keeps the last 30 states of the database.

The backup is not encrypted and also contains the server's key. Only those who may see all receipts should have access to the target.

Restoring: see the [plugin's description](../plugins/groschen/README.md#restoring-a-backup). Afterwards the devices reconnect on their own and send whatever was added since the backup.

## Windows

1. Download `Groschen-Setup-….exe` from the [latest release](https://github.com/MosesCommitsFraud/groschen/releases/latest) and run it.
2. The installer is not signed, so Windows warns: “More info”, then “Run anyway”.
3. The window “Groschen Setup” opens. It shows the folder it installs into; “Ändern” picks another one. If you do not want a shortcut on the desktop, clear the tick. Then “Installieren”.
4. At the end, “Öffnen”.
5. Enter the company code and your name. As soon as an admin has confirmed you, it carries on by itself.

It is installed for your own Windows account only and needs no admin rights. If an older version is there, the window says “Aktualisieren” and the folder stays the same. Otherwise the app downloads new versions itself and shows “Aktualisieren” at the top.

Groschen can be removed in the Windows settings under the installed apps. It asks whether to delete the receipts on the computer as well. They stay on the server.

This is how receipts get in: drag files or Outlook attachments into the window, paste with Ctrl+V, pick them with “Neuer Beleg” (Ctrl+N), or dictate.

## Mac

Not available for download yet. From the repository, with [Rust](https://rustup.rs): `scripts/mac-app.sh` builds `Groschen.app` and a disk image into `target/mac`, for this Mac's processor. The app is signed for this computer only; on another Mac it has to be allowed once in System Settings.

## iPhone

The app is not in the App Store yet. Until then it gets onto your own iPhone (iOS 26.1 or later) from a Mac.

The Mac needs Xcode with your own Apple account (Xcode, Settings, Accounts), [Rust](https://rustup.rs) and XcodeGen:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
```

```bash
brew install xcodegen
```

1. Copy `ios/Config/Local.example.xcconfig` to `Local.xcconfig` and enter your own team and a bundle ID of your own. The team ID has ten characters; with a paid account it is listed in the developer account under “Membership”.
2. Connect the iPhone and unlock it. Developer Mode has to be on (Settings, Privacy & Security).
3. `ios/install.sh` builds the app, installs it and starts it. With several iPhones, add the name; `ios/install.sh --list` shows them.
4. Scan the company code or paste it from the clipboard, together with your name.

This path has not been tried on a real iPhone yet. With a free Apple account an app runs for seven days, then run `ios/install.sh` again, and on the first start the developer has to be trusted on the iPhone (Settings, General, VPN & Device Management). Whether a free account may create everything the app needs (a shared group for app, share extension and widget) has not been checked. A bundle ID that one team has registered is taken for every other team: use the same team for TestFlight later, or a different ID.

TestFlight comes after that: [`TESTFLIGHT.md`](TESTFLIGHT.md).

First steps, and what to do when nothing arrives, are in the [help](HELP.md).

The plus button offers photo, file and dictation. From Mail, Files and other apps, receipts reach Groschen through “Share”, even without a connection.

## A second device of your own

In the settings of the first device, add another one and scan the QR code there or paste the code. It is valid for ten minutes and needs no confirmation.

## Paying out

Groschen moves no money. As soon as “Alle” is on, “Auszahlen” in the desktop app shows an admin who gets how much for everything that has been checked. Transfer the money the way you always do, then press “Ausgezahlt”. Whatever should wait can be left out first. The person sees it in the app, and their iPhone notifies them. A mistake can be taken back in the payout.

What is not reimbursed gets “Ablehnen” and a reason, which the person sees.

Whoever does not enter their receipts themselves: in “Neuer Beleg” an admin chooses whose it is.

## Closing a month

“Monatsabschluss” in the desktop app shows an admin what is still missing in a month. A click leads there. “PDF und Excel speichern” then writes both files into a folder.

## What others may delete

In the desktop app, in the settings under “Verwaltung”, admins set under “Löschen und Speicher” which of their own receipts people may delete, whether they may clear everything of theirs at once, and after how long devices let go of pictures that are on the server. At first people may delete what is open, and devices let go of nothing. Changes reach all devices by themselves.

## Asking the AI

If the server has an AI, “Fragen” in the desktop app answers questions about the receipts, such as who is still waiting for money. It only reads. Amounts can be wrong: what is in no receipt is pointed out, and the receipts it names open with a click.

## Lost device

An admin removes it under “Personen”, or you do it yourself in the settings of another device of yours. For the new device the admin opens the person and picks “Neuer Code”: with it, it belongs to the same person at once. If they sign in with the company code instead, the admin assigns it to the existing person (“Ist schon dabei”). Whoever has made a recovery key (settings, on the iPhone “Geräte”, on the computer “Zugang”) pastes it instead of a code and needs no admin.

## Who sees what

- Everyone sees only their own receipts.
- Admins see everyone's receipts in the desktop app under “Alle”, if they wish only after Windows Hello or Touch ID, which is asked for once a week. On the iPhone they, too, see only their own.
- Whatever was read with doubt is marked and can be confirmed or changed with one click.
