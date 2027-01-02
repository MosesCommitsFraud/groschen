# Privacy in Groschen

[Deutsch](PRIVACY.de.md)

As of 2 January 2027. Applies to the iPhone app, the desktop app for Windows and Mac, and the server. The apps are in German; their labels are quoted here as they appear on screen.

## In short

Receipts only go to the server that your company runs. There is no account, no advertising and no analysis of how you use the apps. The provider of the apps runs no server for others and receives no receipts.

## Who is responsible for what

**Your company** runs the server. It decides who is an admin, which AI reads the receipts and where backups go. It is responsible for everything on the server. Questions about that, and requests for access or deletion, go to your company.

**The provider of the apps** is the owner of this repository and can be reached through [GitHub Issues](https://github.com/MosesCommitsFraud/groschen/issues). Issues are public: do not write anything confidential there, so no receipts and no codes.

## What the apps send to the server

- The name you enter when connecting, and the name of your device.
- Your receipts: photos and files, the text the device recognized on them, the values you enter or change, and what you dictate.
- Your trips and your answers to questions.

Until an admin has approved you, the device sends no receipts and gets none.

## What the server does with it

The server stores people, devices, receipts with their originals, and trips. For every device it remembers when it was last connected. Every change to a receipt is logged with person, time and old value.

**Who sees receipts:** you and the admins of your company. Other employees do not see your receipts.

**AI:** If your company has set up an AI, the server passes the receipt on to it: image and text, together with your name, your trips from that time and details from earlier receipts, so that it can classify the new one. That can be a computer of the company's own or an outside service. Your company knows which one it is. If you ask something under “Fragen”, the server passes on your question, the conversation so far and the details of the receipts and trips you may see, without their pictures. Admins may ask about everybody's receipts; those of people who have switched the AI off are left out. Conversations are only kept on your computer. The apps themselves never talk to an AI.

**Dictation:** The recording goes to the server and from there to the speech model your company has set up. The server does not store it. Only the text stays with the receipt.

**Backup:** If your company has set a target, the server backs up to it every night. The backup is not encrypted.

**Exchange rates:** The server fetches rates from the European Central Bank. Nothing about receipts or people is transferred. The company can switch this off.

**Retention:** Checked receipts are kept for eight years after the end of the year they count for. They cannot be deleted before that. A deleted receipt that was never checked disappears for good after 30 days.

## The connection

Apps and server connect through [iroh](https://www.iroh.computer), encrypted. Only your device and the server can read the data.

Your company sets on the server how the connection is made:

- **Public iroh servers** (default): They help device and server find each other. In doing so they see the IP address and a technical identifier of the device. If there is no direct path, the data also runs through such a relay. The relay cannot read it.
- **The company's own relay:** Then everything runs through that one only.
- **Without a relay:** The connection only works on the same network as the server.

## New versions

The Windows app asks GitHub every six hours whether there is a new version, and downloads it from there. GitHub sees the computer's IP address. Nothing about you or your receipts is transferred. This cannot be switched off. The Mac app does not ask. The iPhone gets new versions through the App Store.

## What is stored on the device

**iPhone:** a copy of your receipts and trips, receipts still waiting to be sent, and your settings. The copy is not part of the iPhone backup. The device's key is in the keychain and is not transferred to another device. The open sum is kept ready for the widget, unless the app is locked. The iPhone recognizes the text on photos itself.

**Windows:** copy, settings and key are in the folder `%LOCALAPPDATA%\Groschen`. The key is encrypted with your Windows account. Windows recognizes the text on images on the computer.

**Mac:** copy and settings are in the folder `~/Library/Application Support/Groschen`, the key is in the keychain.

For admins who switch on “Alle” in the desktop app, other people's receipts are stored there, too.

## Access the device asks you for

| Access | What for |
|---|---|
| Camera (iPhone) | Taking pictures of receipts, scanning the code for connecting |
| Microphone | Dictation. It only runs while you dictate |
| Face ID (iPhone) | Locking the app, if you switch that on in the settings |
| Notifications (iPhone) | Telling you about a question on a receipt. The iPhone notices it itself, no push service is involved |
| Windows Hello or Touch ID (desktop) | Showing everyone's receipts to an admin, if set up that way |

You can refuse any of them. The rest of the app keeps working.

## Deleting

- **One receipt:** in the receipt under “Mehr”, then “Löschen”. This works as long as it has not been checked.
- **Everything on the iPhone:** settings, “Geräte”, “Dieses iPhone trennen”. The receipts on the iPhone and the key are deleted, and the device is signed off at the server. The receipts stay on the server.
- **Everything on the computer:** settings, “Gerät trennen”. When you uninstall it on Windows, Groschen asks whether to delete the receipts on the computer as well.
- **Your receipts on the server:** settings on the iPhone, “Geräte”, “Alles auf dem Server löschen”. Receipts and trips that have not been checked disappear for good after 30 days, and all your devices are signed off. Checked receipts stay as long as your company has to keep them.
- **Anything else on the server:** Ask your company. The provider of the apps has no access to its server.

## Crash reports and App Store

The apps contain no services for analytics or crash reporting. If you have allowed iOS to share analytics with app developers, Apple gives the provider crash reports and usage figures. You change that in the iPhone settings under “Privacy & Security”. Anyone testing the app through TestFlight also sends feedback and crash reports through Apple.

## When you write to us

Questions about the apps come through GitHub Issues. You need a GitHub account for that. Your user name and your message are processed in order to answer (Art. 6(1)(f) GDPR). Both are public. You can change your text there at any time or ask for the entry to be deleted. GitHub's own privacy statement applies to GitHub itself.

## Your rights

You have the right to access, rectification, erasure, restriction of processing, data portability and objection. You can also complain to a data protection authority. Your company is responsible for your receipts. The provider of the apps can neither see nor delete them, because it does not have them.

## Changes

When the apps change, this text is updated. Earlier versions are in the [history on GitHub](https://github.com/MosesCommitsFraud/groschen/commits/main/docs/PRIVACY.md).
