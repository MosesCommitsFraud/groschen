# Plan

[Deutsch](PLAN.de.md)

As of 2 January 2027. All milestones are built, server and Windows installer are published. Everything has only been tested with made-up receipts and a mock AI, on no real iPhone and no Windows PC with a screen. What is still missing for that is listed under [Open](#open). This document applies to everything that gets built and is updated with every change. Short version of the working rules: [`CLAUDE.md`](../CLAUDE.md).

## Goal

Take a photo or share a file, done. The AI on your own server reads what it is, who spent it, what for and how much. Employees see their expenses, admins see all of them, check them and compile them.

- iPhone app (SwiftUI, no iPad, no Android), desktop app (GPUI), server as a container.
- **Windows first.** The desktop app has to work completely there, the Mac comes after.
- The interface is in German only. Everything else in the repo is in English, see [Language](#language).

**Postponed:** DATEV. Tax is still stored per rate, so it can be added later without rebuilding.

**Later, not part of this plan:** trips and overnight rates from the Outlook calendar, customers from the ERP through MCP, mileage allowance, matching against the company credit card.

## Decisions

| Topic | Decision |
|---|---|
| Trust | The server may read receipts, because AI and admins have to see them. The transfer is encrypted |
| Data | The server holds the valid state, devices hold a copy and an outbox |
| Originals | Immutable files, named by SHA-256. SQLite only contains the data about them. Deleted receipts that were never checked disappear after 30 days |
| AI | Any model with an OpenAI-compatible API. Empty setting = the model that is currently running. Never require a particular model |
| Access on the road | Device → iroh → server → AI. The devices never talk to the AI directly. Outgoing, encrypted, direct or through a relay. No VPN, no open port |
| Sign-in | No account, no password. The paired device is the sign-in |
| Shared code | One core in Rust for server, desktop and iPhone |
| Retention | 8 years from the end of the year in which the receipt was created or last checked, whichever is later |

## Sign-in and rights

A device's key lives in the system's keychain.

1. **Invitation**, the normal case: an admin enters a name in the desktop app and gets a code for this person only, as a QR code and as text. It works once and for seven days. Whoever uses it is in at once. A new code for the same person makes the old one worthless.
2. **Company code**, for many at once: whoever has it enters their name and waits until an admin lets them in. Before that the device sees and sends nothing. Both screens show the same six digits, worked out from the keys of server and device: if they match, it is this device and no stranger with a borrowed name.
3. The person pairs further devices of their own with a QR code from a confirmed device.
4. Device lost: the admin blocks it and invites the same person anew. Blocking a person also ends their open codes.
5. All devices lost: the person's **recovery key** works like the code of an own device, but stays valid until a new one is made. The server only stores its hash; the device that made it can show it again.

Both codes are random and long, and they name the server and its key. Without one nobody reaches the sign-in, so no e-mail address and no password are needed.

The iPhone app also works without a server: receipts stay on the device and are sent once it is paired. Until then everything on it may be deleted, and what was deleted is never sent.

**Deleting and storage** are a matter for admins. They set for the whole company, in the desktop app under “Verwaltung”:

| | At first | Choices |
|---|---|---|
| Which of their own receipts and trips people may delete | open ones: no admin has asked about them or rejected them | open, all that were not checked, none |
| Whether people may clear everything of theirs on the server | no | no, yes |
| After how long devices let go of originals that are on the server and were not opened | never | never, 7, 30 or 90 days |

Admins may always delete what was not checked. What was checked stays, whatever is set. The server enforces the first two, every device gets all three with the exchange and offers only what is allowed. Without a setting, a device still keeps no more than 500 MB that it can fetch again. The iPhone follows the rules and has no options for them.

| | Employee | Admin |
|---|---|---|
| Capture, view and change own receipts | yes, change until “checked” | yes |
| View and download other people's receipts | no | yes, only in the desktop app |
| Check, ask a question, reject, pay out, compile | no | yes |
| Invite and confirm people, block devices | no | yes |
| Add and change categories, set what may be deleted | no | yes |

The server checks on **every** request who a receipt belongs to. Only the admin page hands out admin rights. The admin area additionally asks for Windows Hello or Touch ID, if set up, and once confirmed not again for a week on this computer.

## Receipt

**Fields:** what, who, occasion, merchant, date, gross, net and tax per rate, currency, payment method, category, trip, customer or project, cost center. The AI suggests everything, everything can be changed. Categories and cost centers come from lists the admin maintains. Only admins add, change or hide categories: the server refuses everybody else, and the iPhone only shows them. If an older app still sends one of its own, the person is told, and the receipt arrives without a category. The cost center is preset per person and is a matter for whoever checks the receipt: the iPhone does not ask for it and shows it only when something is odd about it.

**Status:** `reading → open → checked → refunded`, plus `question` and `rejected`, each with a text. In the apps: “wird gelesen”, “offen”, “geprüft”, “erstattet”, “Rückfrage”, “Abgelehnt”.

**Paying out:** Groschen moves no money. The admin pays the way they always do and says so in Groschen. A payout belongs to one person and contains checked receipts and trips; each of them remembers payout, time and amount. What was paid with a company card is never in it. A payout can only be taken back as a whole. **Rejecting** needs a reason, and the person sees it. Rejected receipts count in no sum and are in no export.

- **Images:** The phone also recognizes the text itself and sends it along. That way it works with models that cannot read images, too.
- **PDFs:** The contained text first. The device creates preview images so the server stays small.
- **E-invoices** (ZUGFeRD, XRechnung): read the XML directly, without AI.
- **Cross-check:** If only the AI has seen the amount, that is without recognized text and till code, it is always marked. In addition: sums, tax rates, date, duplicate receipts and the TSE QR code of German till receipts. Uncertain values are marked, never silently guessed.
- **AI not reachable:** The receipt stays stored and is read later. Filling in by hand always works; with amount, date and title it counts as open, and the AI never overwrites what has been entered.
- **No AI set up at all:** Groschen works anyway. A new receipt is open at once and says “Ausfüllen” (fill in) until amount and date are there. The original stays with the receipt and is shown next to or above the fields while entering, with the amount as the first field. After that it moves on to the next receipt that is not filled in. E-invoices and till codes are still read, duplicate receipts still detected. Nowhere does it say “Wird gelesen” or “Neu lesen”.
- **Dictation:** fills fields or creates a receipt without a photo.
- **Log:** Every change with person, time and old value.

## Interface

### iPhone

- Five pages in a bar at the bottom: receipts, calendar, enter, trips, settings. **The plus is always in the middle**, so there are three pages or five, never four. The app starts at **enter** (“Eintragen”), never in the camera.
- **Enter** as in a payment app: a large amount and a keypad on full color. “Weiter” asks what it was for and when, then the coin confirms it. Scanning, dictation and files start from here too.
- **Receipts:** on top what is still open, always, also while searching. Below it what was spent this month and in total: the app is a collection of all expenses, not only of the open ones. Then a card for everything that waits for the person, and the rest by month. Search and filters only appear behind the magnifier.
- **Calendar:** a month with the amount spent on each day, below it what the money went to, as a plain list with amount and number of receipts. A tap on a day or on a category shows its receipts.
- **Settings:** devices (pairing, recovery key, disconnecting), AI (on or off for one's own receipts, the model for admins), storage on the server and on the iPhone and the categories (both only to look at), light or dark, lock, about (version, privacy, help, licences), and a switch for the preview with made-up receipts. The preview is off unless somebody switches it on.
- **What can be touched looks like it:** rows that open or change something lie together on a grey surface with lines between them and an arrow, single symbols on a grey circle (`Panel`, `roundKey`). What can only be read stands on the page itself.
- **While somebody waits,** a flat coin turns on its edge (`TurningCoin`): connecting, refreshing, writing down what was said. A receipt that is being read does not move: it is a pale coin with a receipt on it and the words “Wird gelesen”, and turns over once to its category when it has been read. No grids of dots, no bars.
- **One receipt:** coin, title and amount in the middle. Below them either the one thing to do or the progress (entered, checked, refunded). Every value is a row, a tap opens the step for it.
- **Notifications:** a question, a payout (“84,20 € ausgezahlt”) and a rejection with its reason. The iPhone finds out itself, there is no push service. What was decided before it was connected is not told again.
- **Share extension:** images, PDFs and XML from Mail, Files and other apps land directly in Groschen.

### Desktop

- It starts on the **overview**: on top the figures that matter, each leading to what it is made of: still open, to pay out (admins), whose turn it is, to check. Below them what was spent in the month or year, as bars with a table by category, trip or person in the same card. Beside it what waits for the person, first what there is to do and then for what, and the latest receipts; in a smaller window these stand one below the other.
- On the left a bar that leads to the overview and to the receipts: by what has to be done (“Du bist dran”, your turn; “Zu prüfen”, to check; “Auszahlen”, pay out; “Erledigt”, done), by trip and, for admins, by person. The headings “Reisen” (trips) and “Personen” (people) open their pages. It takes the whole height: at the top the name of the app as a wordmark, then the company name, under which admins choose between everybody's receipts and their own, and the search, at the bottom the settings. It folds down to its icons, with the button above the page or Ctrl+B, and glides while it does. In a narrow window it turns into a menu in the title bar.
- The strip above the page does not name the page again: it folds the bar, says what is going on and has “Neuer Beleg” (new receipt).
- **Settings:** their parts stand in the bar in place of the pages, Esc leads back. General (colors, animations, start, checking, compiling), access (recovery key, disconnecting, deleting everything where it is allowed), devices, usage, AI, storage, for admins the company (people, lists, deleting and storage, per diem), keyboard, about.
- **Usage** (“Nutzung”) shows for 30 days or 12 months how many receipts were entered, as a photo, PDF or e-invoice, who filled in the fields and what space they take, broken down by person or model.
- **While something loads,** a piece of a thin ring runs around. What is faster shows none.
- Ctrl+K opens a **command menu** that finds receipts, trips, people, pages and commands.
- **Checking one after the other** (“Prüfen”, admins): the receipt, what was read, and one key each for checked, ask, reject and skip. What looks odd comes first.
- The receipts are a table that sorts by its column heads. A receipt opens as a sheet from the right with image and fields side by side, the list stays behind it. Usable with the keyboard.
- “Neuer Beleg” (new receipt) asks where it comes from: file, by hand or dictation.
- Drag files in, including attachments from Outlook.
- Sums by period, category, trip, project and cost center.
- Dictation as on the iPhone.

### Admin

- The same layout with all people, not a separate program.
- View a receipt, check it, ask a question, reject it, download the original.
- **“Fragen” (ask):** a conversation with the company's AI about the receipts somebody may see. It has no tools and changes nothing. The server works out all sums beforehand; an amount in the answer that is in no receipt and no sum is pointed out. Receipts in the answer open with a click. Receipts can be put to a question, from the question itself or from the menu of a receipt, and a question can be dictated. Conversations are listed by day, can be searched, named and deleted, and are only kept on the computer. Opening the page does not take the keyboard. Receipts of people who do not use the AI are left out, and the answer says how many.
- **“Monatsabschluss” (month end, admins):** what is still missing in a month, each with the way there, the sums per person, side by side where there is room, and one button that writes PDF and Excel into a folder. Nothing is replaced there.
- Admins choose in “Neuer Beleg” whose receipt it is.
- **“Auszahlen” (pay out):** on the left everybody who gets something, with the sum, below them the payouts so far. On the right what is in it, each item can be left out, and one button: “Ausgezahlt”. A note offers to undo it. What is still unchecked is named below.
- **“Listen” (lists):** categories, cost centers and customers and projects, each a table with the receipts and the sum of the year. The line for a new entry is always on top; what is no longer offered stands below.
- **“Spesensätze” (per diem rates):** the rates at home as three large figures, below them the table of the other places, by year and with a search. A rate can be corrected, followed by a new one from a later day on, or deleted, and a place can be added.
- Whatever an admin saves is confirmed with a short note. The iPhone app has none of this: it is for one's own receipts.
- **A person's page:** what is open, what was paid this year and what waits to be checked, the last payouts, devices and access.
- Compilation at a glance: who, what, what for, how much. As a PDF with sums and receipts, as a ZIP of the originals and as Excel.

### Design

- Calm, modern, consistent. One shared set of colors, spacing and type sizes for all apps, light and dark.
- **Text only where it is needed:** no subtitles that repeat the title, no explanatory texts. Empty states: one sentence, one action.
- **Phosphor icons, never Lucide.** No sparkle symbols for AI.
- Amounts with tabular figures, right-aligned.
- Values that can be changed look tappable. Buttons line up.
- **Typeface:** Familjen Grotesk (OFL) on the iPhone. On the desktop Geist (OFL), which reads better in small sizes on a computer screen, and Geist Mono for column heads, counts and keys; there Familjen Grotesk is only the wordmark “Groschen”. All in `crates/app/assets/fonts/`.
- **Color:** mint `#35D98F` is the color of the app. On the desktop it only stands for the one important action, the selection and what is done, amber for whatever waits for somebody, everything else is neutral. On the iPhone “Du bist dran” (your turn) is mint as well.
- Desktop: a calm working window. Every page lies on one ground, divided by hairlines, the bar on the left is set off a little; cards and tables have a fine border. Table rows with hairlines and the sign of the category in front, the status as on the iPhone: its coins and the word beside them. Column heads are small, in capitals and monospaced. Fields are rows in cards (name on the left, value on the right), an empty value reads “Leer”, what is missing or doubtful has an amber row. The main action is on the right.
- **Charts:** plain bars in one color with square corners, a hairline below them, only the first and the last date. No grid, no legend, no decoration. The bar under the pointer keeps its color, the others step back, a small box names the day, the receipts and the amounts. Below the chart the same figures as a table.
- Motion only where it explains something: the sheet slides in, a page comes in softly, the bar on the left glides when it folds, the choice in a switch moves over, the coins turn over when a receipt has been checked, digits roll on when an amount changes. Whoever has set the system to less motion, or turned the animations off in the settings, sees none.
- iPhone: neutral ground and **one** strong color: mint `#35d98f`, for entering, the main button and everything that waits for the person. Only dark (`#101213`) stands on it, never white. As text on white it is `#007e3b`. The typeface is Familjen Grotesk (OFL), its files for all apps lie in `crates/app/assets/fonts/`. Colors and typeface are set only in `ios/Shared/Theme.swift`.
- iPhone: a **coin** with the category stands before every receipt. Pale with a receipt on it: being read. Light: open. Mint: your turn. Dark with a second one behind it: checked. Three: refunded. With a cross: rejected. The word stands beside it, except for “Offen”. One thing per screen.
- iPhone: glass only for controls, headings without a bubble, filters without symbols, no logo above the list.
- Dictation writes live into the field and leaves it open afterwards. On the iPhone it is a sheet like every other step: the words large, below them how loud it is, one mint button. No bubble, no red.
- Nothing that looks like a template or AI-generated: no decorative gradients, no gloss, no illustrations.

### Icon

The **row of coins**: three coins one behind the other, flat, without gradient or shadow.

| File | What for |
|---|---|
| `assets/icon.svg` | Windows, Mac, GitHub |
| `assets/icon-ios.svg` | iPhone, without rounded corners, iOS cuts those itself |
| `assets/icon-klein.svg` | up to 32 pixels, such as the taskbar: only two coins, so the gaps stay open |

Ground mint `#35D98F`, coins `#101213`. The mint is also the color of the apps. Do not change shape or colors without asking.

## Server and admin page

The server can be installed as an Agent Plugin and brings a page following the MCP Apps standard: people with their devices, admin rights, company code, status and AI, storage, backup. It is for whoever runs the server and only has what nobody can do anywhere else. What admins do day to day (receipts, cost centers, lists, per diem rates) is in the desktop app and not here as well. It does not show receipts themselves.

Every button answers beside itself: what it is doing, that it worked, or why not. The page does without HTML forms, because the platform blocks them in its frame without a word.

- Gets by with 512 MB of memory, one CPU core and a read-only container.
- Data lives in a named volume, because plugin platforms often do not allow host folders.
- A second storage location can be entered (S3-compatible or WebDAV, such as a NAS). A backup goes there every night. After restoring, the devices send whatever was added since.
- Accounting records have to be kept for 8 years. Deleting is locked until then.

## Trips and per diem rates

A trip has a start, an end and a place. Rates have a validity period and can be changed.

| Germany 2027 | |
|---|---|
| Day of arrival and departure, from 8 hours | €14 |
| Full day | €28 |
| Overnight stay without a receipt | €20 |
| Reduction for a provided breakfast | €5.60 |
| Reduction for a provided lunch or dinner | €11.20 each |

Rates abroad from the letter of the German Federal Ministry of Finance (BMF) dated 22 December 2026.

## Milestones

In order. Each one ends runnable, with tests, a new version and an updated plan.

### 1. Scaffold

- [x] Workspace, build profiles and CI for Windows, server and iPhone
- [x] Server with database, pairing, people, devices and roles
- [x] Connection through iroh, also from a foreign network (checked only through the relay, without a direct path)
- [x] Admin page and image
- [x] Empty apps for Windows and iPhone that can be paired, with shared colors and icon

*Done when tests prove that nobody can fetch other people's receipts and an unconfirmed or blocked device gets nothing.*

### 2. Receipts in

- [x] Storage of the originals with a checksum
- [x] Outbox on iPhone and desktop
- [x] iPhone: photo with several pages, file, share extension
- [x] Windows: dragging in from Explorer and Outlook (Outlook checked with recreated data only)

*Done when receipts captured offline arrive exactly once, even after an interruption.*

### 3. Reading

- [x] Queue and AI call with an image, falling back to plain text
- [x] Text recognition on the iPhone, text from PDFs, e-invoices
- [x] Cross-check that marks uncertain values, TSE QR code, duplicate receipts

*Done when generated test receipts are right and no wrong amount gets through unmarked.*

### 4. Overview and editing

- [x] List, receipt image and fields on Windows, overview and receipt on the iPhone
- [x] Sums and filters
- [x] Dictation on both

*Done when tests and screenshots on Windows and iPhone are right, light and dark.*

### 5. Admin

- [x] All people, checking, questions, reimbursing
- [x] Downloading and compiling as PDF, ZIP and Excel
- [x] Log, retention, nightly backup

*Done when a backup has been restored.*

### 6. Trips

- [x] Create trips, assign receipts
- [x] Rates at home and abroad, reductions, statement

*Done when examples calculated by hand match.*

### 7. Distribution

- [x] Windows installer with updates, server image
- [x] Mac app: `scripts/mac-app.sh` builds the app and a disk image for Apple silicon. Signed for your own Mac only, without updates and not published
- [x] Short guide for server and apps
- [x] TestFlight prepared but not uploaded: [`TESTFLIGHT.md`](TESTFLIGHT.md)
- [x] The installer opens a setup window of its own, drawn by the app: falling coins are the progress, at the end they form the row of the icon. Every merge that changes the desktop app publishes its version as a release on GitHub
- [x] iPhone: usable without a server, devices, recovery key, AI, storage and categories in the settings, calendar
- [x] iPhone: light or dark and “Über Groschen” in the settings, categories and storage only to look at, dictation as a sheet
- [x] Only admins add categories, and they set what may be deleted and when devices free storage: enforced by the server, set in the desktop app, followed by the iPhone
- [x] Desktop: recovery key, AI, storage and usage in the settings
- [ ] Desktop: show the icons of the categories and pick them, calendar
- [x] Desktop: another typeface, more room used, lists and rates as tables, a fuller chat, a wordmark, Windows Hello only once a week
- [x] App Store Connect: app created, store page in German and English, texts in [`APPSTORE.md`](APPSTORE.md). Nothing uploaded or submitted

*Done when installation and update run through on a fresh Windows.*

### 8. Payouts and invitations

- [x] Pay out per person, take back, reject with a reason
- [x] Tell the iPhone what was paid and what was rejected
- [x] Personal invitation, six digits to compare with the company code
- [x] A page for each person with money, payouts and devices
- [x] Admin page of the plugin cut down to people and server, per diem rates moved to the desktop app

*Done when a month from the receipt to the payout runs through in `crates/whole` and nobody but an admin can pay or invite.*

### 9. Month end

- [x] Checking in one go: large receipt, Enter for “Geprüft”, then the next one, conspicuous ones first
- [x] Closing a month: what is still missing, then PDF and Excel with one click
- [x] Asking the AI about the receipts, in the desktop app
- [x] Admins enter receipts for somebody else
- [ ] Asking the AI on the iPhone

*Done when an admin gets through a month with the keyboard alone.*

## How we work

### Git

- One branch with a worktree per topic, pull request to `main`, merge it yourself as soon as the CI is green. Then delete branch and worktree. Push regularly.
- Commits with the noreply address, without Claude as a co-author and without “Generated with”.
- Raise the version with every new state. On the iPhone the build number goes up by exactly one each time.
- A new server image takes three steps in this order: merge with the new version in `Cargo.toml`, set the tag `server-v<version>`, and only when its CI is green raise `plugin.json`, `mcp.json` and `compose.example.yml` to it in a pull request of its own. That one leaves `Cargo.toml` and the iPhone alone. Platforms read the plugin from `main` and must never find a version without an image; the CI checks that.

### Language

- The interface of the apps stays German.
- Everything that lives in the repo and on GitHub is in English: commits, titles and descriptions of pull requests, branch names, code comments, names in the CI, release notes.
- Every document exists twice: `NAME.md` in English and `NAME.de.md` in German. Whoever changes one changes both in the same pull request. If they differ, the English version applies.
- `CLAUDE.md` exists in English only.
- Older German commits on `main` stay as they are for now, see [Open](#open).

### Public repo

- No real receipts, company names, postal addresses or credentials. No names of other projects of our own, not in commits or pull requests either. Code taken over is renamed completely.
- Local things live in `*.local.md`, `.env*` and `testbelege/`. These files are excluded from Git.

### Allowed without asking

Pushing, opening and merging pull requests, maintaining the GitHub page, publishing server image and Windows installer (as a full release on GitHub), emptying this project's build folders. Making decisions within this plan yourself and recording them here.

### Not allowed

TestFlight and App Store, paid services, changes to other projects, rewriting the Git history on `main`. If a step depends on a person, it goes under “Open” and work continues with the next one.

### Checking

- Windows is built and tested through GitHub Actions. Every pull request to the desktop app stores screenshots, which are looked at before merging.
- iPhone: The CI builds the app and runs its tests in the simulator, in a pull request only if the change can reach the app (`ios/affected.py`). Operating it with a finger runs on your own Mac: `ios/walk.py "iPhone 18 Pro" <folder>`, dark with `--dark`. Run it after every change to the interface and look at the pictures. On GitHub's machines (`iphone-walk.yml`) it never got through, they are too small for it.
- `crates/whole` checks the whole path: capture a receipt without a network, read, check, export, reimburse.
- What the CI cannot show (Windows Hello, dragging from Outlook, microphone) goes as a short list into `docs/WINDOWS-TEST.md` and `docs/WINDOWS-TEST.de.md`.
- Testing uses generated receipts and a mock AI. The machine used for development cannot reach the real AI, and it is not supposed to: only the server has access to the AI. It gets that access in the settings of the plugin, the devices are paired with the code from the admin page. So a real AI is only tested after installation; the tool `groschen_status` says whether it answers.

### Disk space

- All worktrees build into the same `target` folder. Dev profile with `debug = "line-tables-only"`, dependencies without debug info.
- Check before every milestone and after big builds. More than 10 GB in `target` or less than 20 GB free: `cargo clean`.

## Open

None of this holds up the start.

- [ ] Install the plugin on your own platform, enter the address of the AI in its settings and pair a device with the code from the admin page: [guide](GUIDE.md). Then capture a few real receipts. Reading has never run with a real model so far, and the admin page has only been tested in a mock environment.
- [x] The server image on GitHub is publicly available.
- [ ] Go through `docs/WINDOWS-TEST.md` on a real Windows PC.
- [ ] Create `ios/Config/Local.xcconfig` with team and bundle ID, put the app on your own iPhone with `ios/install.sh` and go through the list in `docs/TESTFLIGHT.md`. TestFlight comes last, uploading is done by hand only.
- [ ] App Store Connect: confirm privacy answers, age rating and EU trader status, enter the copyright, add screenshots, upload a build. Suggestions are in [`APPSTORE.md`](APPSTORE.md).
- [x] Try operating the iPhone app in the simulator on your own Mac.
- [ ] Decide whether installer and Mac app should be signed. That costs money every year; without it Windows warns during installation.
- [ ] Have a tax professional look at a sample statement with a trip, and open the Excel file once in real Excel.
- [ ] Enter a target for the nightly backup on the admin page. Until then nothing is backed up.
- [ ] Decide whether the German commit messages on `main` are rewritten in English after the fact. That rewrites history, changes every commit ID and needs a forced push; open branches would have to be moved afterwards.
- [ ] Decide whether backups should be encrypted. At the moment they are readable at the target, including the server's key. Encrypted, they would need a password without which nothing can be restored.
