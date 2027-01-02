# What can only be checked on a real Windows PC

[Deutsch](WINDOWS-TEST.de.md)

The CI checks installer, start, update and uninstall, as well as the interface as screenshots and dropping with
recreated Outlook data. The rest needs a person, once each on Windows 10 and 11.

The app is in German. Its labels are quoted here as they appear on screen.

## Installing
- [ ] Start the installer from the browser. SmartScreen warns because it is not signed: “More info”, “Run anyway”. Then “Groschen Setup” opens, and no second window beside it.
- [ ] The coins fall smoothly, also during the installation. When the window is dragged, they slide along. At the end the row of coins from the icon stands there.
- [ ] Switch off “Animation effects” in Windows: the coins are in their place at once.
- [ ] Enter installs, Esc closes. The window cannot be resized.
- [ ] “Ändern”: pick another folder, also one with spaces and umlauts. After “Installieren” the app is there, and “Öffnen” starts it.
- [ ] Pick a folder you may not write to, such as `C:\Program Files`: “Das hat nicht geklappt” gives the reason, “Zurück” leads back to the choices.
- [ ] Without the tick at “Verknüpfung auf dem Desktop”: nothing on the desktop, Groschen is in the Start menu all the same.
- [ ] During “Wird installiert” the window cannot be closed, not even with Alt+F4.
- [ ] Start the installer again while the same version is installed: “Groschen neu installieren”.
- [ ] Start the installer over an older version: “Groschen aktualisieren” with “Von … auf …”, the folder cannot be changed. Afterwards connection and receipts are still there.
- [ ] Start the installer while Groschen is running: the window says so on a coloured ground. After closing the app it carries on, or it works on the second try through “Zurück”.
- [ ] Two screens with different scaling: drag the window to the other one. Type stays sharp, nothing is cut off.
- [ ] With the next version, “Aktualisieren” appears at the top of the app. Afterwards it is back with the new version, without “Groschen Setup” appearing.
- [ ] A link `groschen:GR1-…` opens the app with the code.

## Window
- [ ] The window can be dragged by the strip at the very top: between the button that folds the bar and “Neuer Beleg”. Nothing further down drags it. A double click there maximizes. Company menu, “Neuer Beleg” and window buttons react to the first click.
- [ ] The typefaces (Familjen Grotesk, and Geist Mono in column heads and counts) are sharp at 100, 125 and 150 percent, umlauts, ß and € are right.
- [ ] Ctrl+K opens the command menu from every page, also while typing in a field. Arrow keys, Enter and Esc work in it.
- [ ] Fold the bar on the left: only the icons stay, a tip shows the name of each. The coins beside the company name are sharp at 100, 125 and 150 percent. After restarting the app it is still folded.
- [ ] Settings: make a recovery key under “Zugang” and use it on another device. Turn the AI off and on. As an admin, free space under “Speicher” and open a receipt afterwards: its picture comes back. Under “Verwaltung”, set “Eigene Belege und Reisen löschen” to “Keine”: on the computer of somebody who is not an admin, “Löschen” is gone after a moment. Turn “Animationen” off: the receipt appears at once.
- [ ] Settings, “Zusammenstellen”: choose a folder. The next compilation suggests it.
- [ ] Settings, “Darstellung”: with “Wie das System” the app changes together with Windows. “Groß” makes the type larger everywhere, nothing is cut off. While the settings are open, the window can still be moved and closed at the top.
- [ ] On the overview, move the pointer along the bars: the box with the amounts follows without flickering. Changing between “Monat” and “Jahr” does not stutter.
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
- [ ] Settings, “KI”: choose another microphone and another language. The next dictation uses both. Without that microphone plugged in, the one of the system is used.
- [ ] Block the microphone in the Windows settings: the message says what to do.

## Checking (admin)
- [ ] “Prüfen” on the overview: Enter checks, R asks, A rejects, the right arrow skips. While typing in a field these keys write and do nothing else.

## People and payouts (admin)
- [ ] “Personen”, “Einladen”: enter a name, scan the code with an iPhone. It is in at once, without anybody letting it in. The same code does not work a second time.
- [ ] Sign in on another device with the company code: the six digits under “Personen” are the same as on its screen.
- [ ] “Auszahlen”: pay one person, then “Rückgängig”. Pay again: the person's iPhone notifies them once the app has been in the background for a while.
- [ ] Reject a receipt with a reason: the iPhone notifies and shows the reason.
- [ ] “Spesensätze”: change a rate and save. A note confirms it, and a trip in that place counts with the new rate. Put the old one back.
- [ ] Admin page of the plugin: open a person, choose “Admin” under “Rolle”, save. It says so beside the button, and the admin pages appear in that person's desktop app within a few seconds.

- [ ] “Neuer Beleg” for somebody else, once with a file and once dictated: both belong to that person.

## Month end (admin)
- [ ] “Monatsabschluss”, “PDF und Excel speichern”: choose a folder, both files are in it and open. Once more: the first ones are still there.

## Asking
- [ ] “Fragen” with the company's real AI: a question about a sum, one about a single receipt, one after that which refers to it. The amounts are right and the receipts open.
- [ ] Cancel while it is answering, then ask again.

## All receipts (admin)
- [ ] “Alle” asks for Windows Hello. Cancelling leaves “Meine” in place.
- [ ] Without Windows Hello set up, it carries on without asking.
- [ ] After restarting the app, it says “Meine” again.
