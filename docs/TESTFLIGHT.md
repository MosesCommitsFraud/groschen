# Distributing the iPhone app through TestFlight

[Deutsch](TESTFLIGHT.de.md)

Uploading is done by hand only. No script and no CI does it.

## Set up once

1. Copy `ios/Config/Local.example.xcconfig` to `Local.xcconfig` and enter your team and your own bundle ID. The file stays local.
2. Be signed in to Xcode with the team's Apple account (Settings, Accounts). The first time, `ios/release.sh` lets Xcode create:
   - App IDs: `<bundle ID>`, `<bundle ID>.share`, `<bundle ID>.widget`
   - App group: `group.<bundle ID>`. Without it, shared items do not arrive and the widget stays empty.
3. The app “Groschen: Spesen” with the bundle ID `app.groschen.ios` already exists in App Store Connect, primary language German. If you build for a team of your own, create one with your bundle ID.

## Every version

1. The build number in `ios/project.yml` has to be higher than the one uploaded last.
2. After Rust dependencies have changed, run `ios/scripts/licenses.py`.
3. `ios/release.sh` builds the archive and checks that it contains no paths from your own Mac.
4. `open ios/build/Groschen.xcarchive`, in the Organizer “Distribute App”, “TestFlight Internal Only” or “App Store Connect”.

## Answers for App Store Connect

| Question | Answer |
|---|---|
| Encryption | Apple asks with every build. The app encrypts the connection to the server with standard methods (TLS 1.3), but with its own library in addition to the one in iOS. The answer is a declaration to Apple and belongs to the owner of the app. Once it is settled, it goes into `ios/project.yml` as `ITSAppUsesNonExemptEncryption` |
| Data collected | None. Receipts only go to the company's own server |
| Sign-in for review | Not needed: “Vorschau mit Beispielen” in the settings shows everything with made-up receipts |
| For testing | Scan a receipt, change values, create a trip, share from Mail or Files |

The texts of the store page, the notes for the reviewers and suggestions for Apple's questions are in [`APPSTORE.md`](APPSTORE.md).

Internal testers (up to 100, within the team) need no review by Apple, external ones do.

## Try on a real iPhone first

`ios/install.sh` puts the app on a connected iPhone without TestFlight. The simulator has neither a camera nor a microphone.

- [ ] Till receipt, A4 invoice and a receipt longer than the picture: is it found, does it trigger by itself, is the text sharp?
- [ ] Low light (the lamp comes on), glossy paper (hint), dark and light table
- [ ] Adjust corners, reorder pages
- [ ] Dictation, also with headphones and with a call in between
- [ ] Sharing from Mail, Files, Photos and Safari while Groschen is closed
- [ ] Connect with the company code, on the company network and on the road
- [ ] Airplane mode: take a receipt, close the app, airplane mode off. Is it there later?
- [ ] Ask a question in the admin area: does the notification arrive?
- [ ] Widget, Control Center, Action button, lock with Face ID

Overview, receipt, trip, plus menu and connecting have been walked through in the simulator, light, dark and with the largest type (`ios/walk.py`). What cannot be checked there:

- [ ] Everything once with VoiceOver
- [ ] Connect with a real second device, also to a different server while receipts are still unsent
