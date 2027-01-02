# Texts and answers for App Store Connect

[Deutsch](APPSTORE.de.md)

To copy from. The number in brackets is the maximum length, the counted length is below it. The app is in German only, the store page is in German and English. This file has the English texts, [`APPSTORE.de.md`](APPSTORE.de.md) the German ones.

## General

| Field | Value |
|---|---|
| Name (30) | Groschen: Expenses |
| Bundle ID | app.groschen.ios |
| SKU | groschen-ios |
| Primary language | German, also English (U.K.), which the German App Store shows to people who use English |
| Category | Business, second: Finance |
| Price | Free, no in-app purchases |
| Copyright | Year and your own name |
| Privacy policy URL | https://github.com/MosesCommitsFraud/groschen/blob/main/docs/PRIVACY.md |
| Support URL | https://github.com/MosesCommitsFraud/groschen/blob/main/docs/HELP.md |
| Release | Manually |

## Subtitle (30)

29 characters.

```text
Send receipts to your company
```

## Promotional text (170)

164 characters.

```text
Photograph a receipt or share it from Mail. Groschen sends it to your company's own server and nowhere else. No account, no ads, no analytics. The app is in German.
```

## Keywords (100)

96 characters.

```text
receipt,travel,invoice,reimbursement,scanner,business trip,per diem,self-hosted,e-invoice,German
```

## Description (4000)

2180 characters.

```text
Groschen is an expense app for companies that keep their receipts on a server of their own. Your company runs this server itself. Without it you can collect your expenses on the iPhone, and they are sent as soon as it is paired. “Vorschau mit Beispielen” (preview with samples) in the settings shows the app with made-up receipts.

The app is in German only. It is made for companies in Germany, with German per diem rates and tax.

Connect
Your company gives you a code, as a QR code or as text. You scan it or paste it and enter your name. An admin approves you once. There is no account and no password.

Capture receipts
The plus button takes a photo, picks a file, dictates, or enters an expense without a receipt. The camera finds the paper, triggers by itself and also captures several pages. Pictures, PDFs and e-invoices from Mail, Files and other apps reach Groschen through “Share”. Without a connection the receipt waits on the iPhone and is sent later.

Reading
If your company has set up an AI on the server, it reads merchant, date, amount and tax. The iPhone recognizes the text on the photo itself and sends it along. Uncertain values are marked. You can change everything until the receipt has been checked. Without an AI you enter the values yourself, and the photo stays with the receipt. Dictation needs a speech model on the server.

Overview
You see the sum of your expenses and how much of it is still open. Search and filter by status, period, category and trip. If an admin has a question, the iPhone tells you, and you answer right at the receipt.

Trips
Create a trip with start, end and place, and assign receipts to it. Groschen works out the meal allowance and shows what you get.

Also
A widget shows the open sum. Scanning and dictating can be added to Control Center. If you like, Face ID locks the app.

Your data
Receipts go encrypted to your company's server and to nobody else. Your company's admins see them there. The provider of the app runs no server and sees no receipts. There are no ads and no analytics.

Groschen is open source. You find the server and the app for Windows through the support page. The mobile app is for iPhone only.
```

## What's new in this version (4000)

47 characters.

```text
The first version of Groschen in the App Store.
```

## Notes for the reviewers (4000)

2849 characters, the same for both languages. Do not tick “Sign-in required”: there is no sign-in.

```text
Groschen is an expense app for companies. Employees photograph receipts, and the app sends them to a server that the employee's own company runs. The server is open source and any company can run it. The app is in German only.

NO LOGIN
There is no account and no sign-in. A device is paired once with a code from the company, and an admin of that company approves it. We do not run a server for users, so there is no demo account or code we could give you.

SEEING EVERYTHING WITHOUT A SERVER
1. Start the app. In the bar at the bottom tap the gear icon and switch on "Vorschau mit Beispielen".
2. The first icon in the bar now shows made-up receipts of a made-up person. In this mode the app talks to no server.
3. Tap a receipt to see its pages and values. All values can be changed.
4. The plus in the middle of the bar is for a new expense: type an amount, or tap "Scannen" (camera with automatic capture). The microphone at the top is for dictation, "Datei" is in the menu beside it. A receipt added in this mode stays at "Wird gelesen", because no server reads it. Open it and enter the amount, the date and what it was by hand. "Diktat" records and then returns a fixed sample sentence.
5. Calendar icon: what was spent on which day. Suitcase icon: trips with the meal allowance. The switch in the settings ends this mode. Without it the app is empty and can be used on its own.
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

## Answers you have to confirm

These are suggestions. You make these declarations to Apple, so read them first and change what is not right for you.

| Question | Suggestion | Why |
|---|---|---|
| Privacy: does the app collect data? | No, no data collected | Apple asks about what the provider of the app and its partners receive. That is nothing: receipts go to the company's server, and there are no analytics services. `PrivacyInfo.xcprivacy` says the same. Without a relay of your own, the public iroh servers see the IP address and a device identifier. If you run a server that others use, you receive data there as its operator |
| Tracking | No | No ads, no identifiers, no outside services in the app |
| Age rating | “No” or “None” throughout | No outside content, no web access, no purchases. Questions and answers belong to a receipt and only pass between admin and employee of the same company. If Apple asks about messages between users, you have to decide whether that counts |
| Encryption | Apple asks for every build, because `ITSAppUsesNonExemptEncryption` is not in it. Suggestion: yes, the app uses encryption, with standard algorithms in addition to those in iOS | The app encrypts the connection to the server with standard methods (TLS 1.3), but with a library of its own instead of the one in iOS. Apple may want a document for France, unless the app is not offered there. Whether an exemption applies is for you to decide |
| Content rights | No third-party content | The symbols come from iOS, the libraries are freely licensed and listed in the app under settings, “Über Groschen”, “Lizenzen”. The receipts of the preview are made up |
| Trader in the EU (DSA) | Not a trader, if you offer the app as a private person and for free | If the developer account belongs to a company or the app is part of your profession, you are a trader. Apple then shows address, phone number and e-mail publicly |

## What is still missing before submitting

- Screenshots. Best taken with “Vorschau mit Beispielen” switched on, where only made-up receipts are shown. `ios/walk.py "iPhone 18 Pro" <folder>` saves some. English uses the German ones if it has none of its own.
- An uploaded build, see [`TESTFLIGHT.md`](TESTFLIGHT.md).
- If Apple wants access in spite of the notes, a reachable server with a company code is needed for the time of the review. The code then only goes into App Store Connect, never into this repo.
