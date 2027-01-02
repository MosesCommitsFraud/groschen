# Groschen: Help

[Deutsch](HELP.de.md)

Groschen belongs to a server that your company runs itself. How to set one up is in the [guide](GUIDE.md). Until the iPhone is paired it keeps your expenses to itself and sends them afterwards. If you only want to see what the app looks like with something in it, switch on “Vorschau mit Beispielen” in the settings. All receipts there are made up.

The app is in German. Its labels are quoted here as they appear on screen.

## First steps on the iPhone

1. **Get the code.** Your admin gives you a code, as a QR code or as text. It is either an invitation meant only for you or the company code for everybody.
2. **Connect.** Open the settings (gear icon), then “Geräte”. Tap “Code scannen” and point the camera at the QR code. If you have the code as text, copy it and tap “Code einfügen”. Then enter your first and last name and tap “Verbinden”.
3. **Wait, if necessary.** With an invitation you are in at once. With the company code an admin has to approve you once. Until then it says “Wartet auf Freigabe” with a six-digit number: the admin sees the same one and recognizes your iPhone by it. You can already enter expenses. After that it carries on by itself, you do not have to tap anything.
4. **Take the first receipt.** The plus in the middle of the bar, then “Scannen”. Hold the iPhone over the receipt, the camera triggers by itself. If the receipt has several pages, take them one after the other. “Fertig” sends it to the server.

Without paper, type the amount and tap “Weiter”. Dictation is behind the microphone at the top, “Datei” (file) in the menu beside it.

## Recovery key

In the settings under “Geräte” you create a recovery key. If you lose all your devices, you paste it on a new one instead of a code and have your receipts back. Keep it like a password, and not only on the iPhone. If somebody else has seen it, renew it: the old one is then worth nothing.

## Categories

The settings show under “Kategorien” which ones there are. If one is missing, ask your admin: they keep the list for the whole company.

## Deleting

“Löschen” is under “Mehr” in a receipt or trip, or appears when you swipe its row to the left. If it is missing, you may not delete this one: your company decides that, and what was checked always stays. Ask your admin.

## Sharing from other apps

In Mail, Files, Photos or another app, select the picture or PDF, tap “Share” and choose Groschen. Add a note if you like, then “Hinzufügen”. This also works without a connection and while Groschen is closed. If Groschen is missing from the list, it is under “More” at the end of the row of apps.

## When nothing arrives

**The overview says “Keine Verbindung”.**
The iPhone cannot reach the server at the moment. Your receipts are safe on the iPhone and are sent as soon as it works again. Check whether you have a connection. Pull the overview down, and the app tries again at once. If it stays that way, ask your admin whether the server is running.

**It stays at “Wartet auf Freigabe”.**
No admin has approved you yet.

**It says “Kein Zugang”.**
An admin has blocked your access. Ask them.

**A receipt stays at “Wird gelesen”.**
The receipt has arrived, but the AI on the server has not read it yet. You can open it and fill it in yourself. With an amount, a date and a title it counts as open.

**A shared receipt does not show up.**
Open Groschen once. The app takes over shared items as soon as it is open. If you are not connected yet, they wait until you are.

**The overview says “Nicht übernommen”.**
The server has rejected a change. The reason is given next to it. “Verstanden” dismisses the notice.

**The code is not accepted.**
The code has to be complete. An invitation works once and for seven days; if it has run out, ask your admin for a new one. The code for another device of your own is only valid for ten minutes, after that the first device shows a new one.

**Dictation does not work.**
Dictation needs a speech model on the server. Your admin knows whether one is set up. Groschen also has to be allowed to use the microphone.

**It says “Abgelehnt”.**
An admin will not pay for this receipt or this trip. The reason is given in it. If it is a mistake, talk to them: they can open it again.

**You were not notified.**
Groschen needs permission for notifications. The iPhone asks the server itself, and iOS decides when it may do that in the background, so it can take a while. It tells you about questions, payouts and rejections. In the app you see all of that at once.

## More devices and Windows

You connect a second device of your own in the settings under “Geräte”, “Gerät hinzufügen”. What to do about a lost device and how to install the app on Windows is in the [guide](GUIDE.md).

## Reporting problems

Open an entry under [GitHub Issues](https://github.com/MosesCommitsFraud/groschen/issues). You need a GitHub account for that. Issues are public: do not attach real receipts or write down any codes.

It helps to know the version, the device and what you did last. The version is at the very bottom of the settings.

If it is about your receipts, your access or your company's server, your admin can help. The provider of the app has no access to them.

[Privacy](PRIVACY.md)
