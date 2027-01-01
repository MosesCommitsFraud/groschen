# Was nur an einem echten Windows-PC zu prüfen ist

Installer, Start, Update und Deinstallation prüft die CI, ebenso die Oberfläche als Bildschirmfotos und das Ablegen
mit nachgebauten Outlook-Daten. Der Rest braucht einen Menschen, Windows 10 und 11 je einmal.

## Installieren
- [ ] Installer aus dem Browser starten. SmartScreen warnt, weil er nicht signiert ist: „Weitere Informationen“, „Trotzdem ausführen“. Danach öffnet sich „Groschen Setup“ und kein zweites Fenster daneben.
- [ ] Das Fenster lässt sich nicht in der Größe ändern. Die Eingabetaste installiert, Esc schließt.
- [ ] „Ändern“: einen anderen Ordner wählen, auch einen mit Leerzeichen und Umlauten. Nach „Installieren“ liegt die App dort, und „Öffnen“ startet sie.
- [ ] Einen Ordner wählen, in den man nicht schreiben darf, etwa `C:\Program Files`: „Das hat nicht geklappt“ nennt den Grund, „Zurück“ führt wieder zur Auswahl.
- [ ] Ohne Haken bei „Verknüpfung auf dem Desktop“: Auf dem Desktop liegt nichts, im Startmenü steht Groschen trotzdem.
- [ ] Während „Wird installiert“ lässt sich das Fenster nicht schließen, auch nicht mit Alt+F4. Balken und Prozent laufen bis zum Ende durch.
- [ ] Windows auf dunkel stellen und den Installer starten: Das Fenster ist dunkel und gut lesbar.
- [ ] Installer noch einmal starten, während dieselbe Version installiert ist: „Groschen neu installieren“.
- [ ] Installer über eine ältere Version starten: „Groschen aktualisieren“ mit „Von … auf …“, der Ordner lässt sich nicht ändern. Danach sind Verbindung und Belege noch da.
- [ ] Installer starten, während Groschen läuft: Das Fenster sagt, dass Groschen noch läuft. Nach dem Schließen der App geht es weiter, oder es klappt über „Zurück“ beim zweiten Versuch.
- [ ] Zwei Bildschirme mit verschiedener Skalierung: Das Fenster auf den anderen ziehen. Die Schrift bleibt scharf, nichts ist abgeschnitten.
- [ ] Beim nächsten Stand erscheint in der App oben „Aktualisieren“. Danach ist sie mit der neuen Version wieder da, ohne dass das Fenster „Groschen Setup“ erscheint.
- [ ] Ein Link `groschen:GR1-…` öffnet die App mit dem Code.

## Fenster
- [ ] Das Fenster lässt sich an den Leisten oben ziehen: über der Seitenleiste, neben dem Dateinamen, neben dem Zustand des Belegs. Weiter unten zieht nichts: bei schmalem Fenster nur die Leiste mit dem Seitenmenü. Doppelklick dort maximiert. „Mehr“ liegt links neben den Fensterknöpfen und bleibt erreichbar, das Kreuz zum Schließen des Belegs steht am linken Ende der Leiste.
- [ ] Maus über „Maximieren“ zeigt die Anordnungen (Windows 11), Win+Pfeiltasten und Ziehen an den Rand gehen.
- [ ] Zwei Bildschirme mit verschiedener Skalierung: Schrift bleibt beim Verschieben scharf.
- [ ] Hell und dunkel in Windows umstellen, die App folgt sofort.

## Hinzufügen
- [ ] PDF-Anhang aus dem klassischen Outlook in die Liste ziehen; mehrere auf einmal; einen auf einen offenen Beleg.
- [ ] Dasselbe aus dem neuen Outlook und aus Outlook im Browser.
- [ ] Bildschirmausschnitt (Win+Umschalt+S) mit Strg+V einfügen.
- [ ] HEIC-Foto vom iPhone (Windows 10 braucht dafür die HEIF-Erweiterung).
- [ ] Foto eines Belegs mit Umlauten: Mit deutschem Windows stimmen sie im erkannten Text.

## Diktat
- [ ] Strg+D: Windows fragt nach dem Mikrofon, Pegel schlägt aus, Text erscheint beim Sprechen.
- [ ] Mikrofon in den Windows-Einstellungen sperren: Die Meldung sagt, was zu tun ist.

## Alle Belege (Admin)
- [ ] „Alle“ fragt nach Windows Hello. Abbrechen lässt „Meine“ stehen.
- [ ] Ohne eingerichtetes Windows Hello geht es ohne Frage weiter.
- [ ] Nach einem Neustart der App steht wieder „Meine“ da.
