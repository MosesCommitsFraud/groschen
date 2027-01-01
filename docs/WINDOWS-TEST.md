# What can only be checked on a real Windows PC

[Deutsch](WINDOWS-TEST.de.md)

The CI checks installer, start, update and uninstall, as well as the interface as screenshots and dropping with
recreated Outlook data. The rest needs a person, once each on Windows 10 and 11.

The app is in German. Its labels are quoted here as they appear on screen.

## Installing
- [ ] Start the installer from the browser. SmartScreen warns because it is not signed: “More info”, “Run anyway”.
- [ ] With the next version, “Aktualisieren” appears at the top; afterwards the app is back with the new version.
- [ ] A link `groschen:GR1-…` opens the app with the code.

## Window
- [ ] The window can be dragged by the strip at the very top: left of the company name and between search and window buttons. Nothing further down drags it. A double click there maximizes. Search, company menu and window buttons react to the first click.
- [ ] The typeface (Familjen Grotesk) is sharp at 100, 125 and 150 percent, umlauts, ß and € are right.
- [ ] A receipt slides in from the right and out again with Esc, the cross or a click beside it, without stuttering. With animation effects turned off in Windows it appears at once.
- [ ] Hovering over “Maximize” shows the snap layouts (Windows 11), Win+arrow keys and dragging to the edge work.
- [ ] Two screens with different scaling: type stays sharp when the window is moved.
- [ ] Switch Windows between light and dark, the app follows at once.

## Adding
- [ ] “Neuer Beleg” (new receipt): drag files onto the dashed area, choose a file, enter without a receipt, dictate.
- [ ] Drag a PDF attachment from classic Outlook into the list; several at once; one onto an open receipt.
- [ ] The same from the new Outlook and from Outlook in the browser.
- [ ] Paste a screen snip (Win+Shift+S) with Ctrl+V.
- [ ] HEIC photo from the iPhone (Windows 10 needs the HEIF extension for this).
- [ ] Photo of a receipt with umlauts: with a German Windows they are right in the recognized text.

## Dictation
- [ ] Ctrl+D: Windows asks for the microphone, the level moves, text appears while speaking.
- [ ] Block the microphone in the Windows settings: the message says what to do.

## All receipts (admin)
- [ ] “Alle” asks for Windows Hello. Cancelling leaves “Meine” in place.
- [ ] Without Windows Hello set up, it carries on without asking.
- [ ] After restarting the app, it says “Meine” again.
