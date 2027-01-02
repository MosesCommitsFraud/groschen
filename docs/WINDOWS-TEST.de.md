# Was nur an einem echten Windows-PC zu prüfen ist

[English](WINDOWS-TEST.md)

Installer, Start, Update und Deinstallation prüft die CI, ebenso die Oberfläche als Bildschirmfotos und das Ablegen
mit nachgebauten Outlook-Daten. Der Rest braucht einen Menschen, Windows 10 und 11 je einmal.

## Installieren
- [ ] Installer aus dem Browser starten. SmartScreen warnt, weil er nicht signiert ist: „Weitere Informationen“, „Trotzdem ausführen“. Danach öffnet sich „Groschen Setup“ und kein zweites Fenster daneben.
- [ ] Die Münzen fallen flüssig, auch während der Installation. Wird das Fenster gezogen, rutschen sie mit. Am Ende steht die Münzreihe aus dem Icon.
- [ ] In Windows „Animationseffekte“ ausschalten: Die Münzen liegen gleich an ihrem Platz.
- [ ] Die Eingabetaste installiert, Esc schließt. Die Größe des Fensters lässt sich nicht ändern.
- [ ] „Ändern“: einen anderen Ordner wählen, auch einen mit Leerzeichen und Umlauten. Nach „Installieren“ liegt die App dort, und „Öffnen“ startet sie.
- [ ] Einen Ordner wählen, in den man nicht schreiben darf, etwa `C:\Program Files`: „Das hat nicht geklappt“ nennt den Grund, „Zurück“ führt wieder zur Auswahl.
- [ ] Ohne Haken bei „Verknüpfung auf dem Desktop“: Auf dem Desktop liegt nichts, im Startmenü steht Groschen trotzdem.
- [ ] Während „Wird installiert“ lässt sich das Fenster nicht schließen, auch nicht mit Alt+F4.
- [ ] Installer noch einmal starten, während dieselbe Version installiert ist: „Groschen neu installieren“.
- [ ] Installer über eine ältere Version starten: „Groschen aktualisieren“ mit „Von … auf …“, der Ordner lässt sich nicht ändern. Danach sind Verbindung und Belege noch da.
- [ ] Installer starten, während Groschen läuft: Das Fenster sagt auf farbigem Grund, dass Groschen noch läuft. Nach dem Schließen der App geht es weiter, oder es klappt über „Zurück“ beim zweiten Versuch.
- [ ] Zwei Bildschirme mit verschiedener Skalierung: Das Fenster auf den anderen ziehen. Die Schrift bleibt scharf, nichts ist abgeschnitten.
- [ ] Beim nächsten Stand erscheint in der App oben „Aktualisieren“. Danach ist sie mit der neuen Version wieder da, ohne dass „Groschen Setup“ erscheint.
- [ ] Ein Link `groschen:GR1-…` öffnet die App mit dem Code.

## Fenster
- [ ] Das Fenster lässt sich an der Leiste ganz oben ziehen: zwischen dem Knopf zum Einklappen und „Neuer Beleg“. Weiter unten zieht nichts. Doppelklick dort maximiert. Firmenmenü, „Neuer Beleg“ und Fensterknöpfe reagieren auf den ersten Klick.
- [ ] Die Schriften (Familjen Grotesk, in Spaltenköpfen und Zählern Geist Mono) sind bei 100, 125 und 150 Prozent scharf, Umlaute, ß und € stimmen.
- [ ] Strg+K öffnet das Befehlsmenü von jeder Seite aus, auch beim Schreiben in einem Feld. Pfeiltasten, Eingabe und Esc gehen darin.
- [ ] Die Leiste links einklappen: Nur die Icons bleiben, ein Hinweis zeigt jeweils den Namen. Die Münzen neben dem Firmennamen sind bei 100, 125 und 150 Prozent scharf. Nach einem Neustart der App ist sie noch eingeklappt.
- [ ] Einstellungen: unter „Zugang“ einen Wiederherstellungsschlüssel erstellen und auf einem anderen Gerät benutzen. Die KI aus- und einschalten. Als Admin unter „Speicher“ Platz freigeben und danach einen Beleg öffnen: Das Bild kommt wieder. Unter „Verwaltung“ „Eigene Belege und Reisen löschen“ auf „Keine“ stellen: Am Computer von jemandem, der kein Admin ist, fehlt „Löschen“ nach einem Moment. „Animationen“ ausschalten: Der Beleg erscheint sofort.
- [ ] Einstellungen, „Zusammenstellen“: einen Ordner wählen. Beim nächsten Zusammenstellen wird er vorgeschlagen.
- [ ] Einstellungen, „Darstellung“: Mit „Wie das System“ wechselt die App zusammen mit Windows. „Groß“ macht die Schrift überall größer, nichts ist abgeschnitten. Auch bei offenen Einstellungen lässt sich das Fenster oben verschieben und schließen.
- [ ] Auf der Übersicht mit der Maus über die Balken fahren: Das Feld mit den Beträgen folgt, ohne zu flackern. Der Wechsel zwischen „Monat“ und „Jahr“ ruckelt nicht.
- [ ] Ein Beleg gleitet von rechts herein und mit Esc, Kreuz oder Klick daneben wieder hinaus, ohne zu ruckeln. Sind die Animationseffekte in Windows aus, erscheint er sofort.
- [ ] Maus über „Maximieren“ zeigt die Anordnungen (Windows 11), Win+Pfeiltasten und Ziehen an den Rand gehen.
- [ ] Zwei Bildschirme mit verschiedener Skalierung: Schrift bleibt beim Verschieben scharf.
- [ ] Hell und dunkel in Windows umstellen, die App folgt sofort.

## Hinzufügen
- [ ] „Neuer Beleg“: Dateien auf die gestrichelte Fläche ziehen, Datei wählen, ohne Beleg eintragen, diktieren.
- [ ] PDF-Anhang aus dem klassischen Outlook in die Liste ziehen; mehrere auf einmal; einen auf einen offenen Beleg.
- [ ] Dasselbe aus dem neuen Outlook und aus Outlook im Browser.
- [ ] Bildschirmausschnitt (Win+Umschalt+S) mit Strg+V einfügen.
- [ ] HEIC-Foto vom iPhone (Windows 10 braucht dafür die HEIF-Erweiterung).
- [ ] Foto eines Belegs mit Umlauten: Mit deutschem Windows stimmen sie im erkannten Text.

## Diktat
- [ ] Strg+D: Windows fragt nach dem Mikrofon, Pegel schlägt aus, Text erscheint beim Sprechen.
- [ ] Einstellungen, „KI“: ein anderes Mikrofon und eine andere Sprache wählen. Das nächste Diktat benutzt beides. Ist das Mikrofon nicht angeschlossen, gilt das des Systems.
- [ ] Mikrofon in den Windows-Einstellungen sperren: Die Meldung sagt, was zu tun ist.

## Prüfen (Admin)
- [ ] „Prüfen“ auf der Übersicht: Eingabe prüft, R fragt zurück, A lehnt ab, Pfeil nach rechts überspringt. Beim Schreiben in einem Feld schreiben diese Tasten nur.

## Personen und Auszahlen (Admin)
- [ ] „Personen“, „Einladen“: einen Namen eingeben, den Code mit einem iPhone scannen. Es ist sofort dabei, ohne dass jemand es hereinlässt. Derselbe Code geht kein zweites Mal.
- [ ] Auf einem anderen Gerät mit dem Firmencode anmelden: Die sechs Ziffern unter „Personen“ sind dieselben wie auf seinem Bildschirm.
- [ ] „Auszahlen“: eine Person auszahlen, dann „Rückgängig“. Noch einmal auszahlen: Das iPhone der Person meldet es, nachdem die App eine Weile im Hintergrund war.
- [ ] Einen Beleg mit Grund ablehnen: Das iPhone meldet es und zeigt den Grund.
- [ ] „Spesensätze“: einen Satz ändern und speichern. Ein Hinweis bestätigt es, und eine Reise an diesen Ort rechnet mit dem neuen Satz. Den alten wieder eintragen.
- [ ] Verwaltungsseite des Plugins: eine Person öffnen, unter „Rolle“ „Admin“ wählen, speichern. Das steht dann neben dem Knopf, und in der Desktop-App dieser Person erscheinen nach wenigen Sekunden die Seiten für Admins.

- [ ] „Neuer Beleg“ für jemand anderen, einmal mit Datei und einmal diktiert: Beide gehören dieser Person.

## Monatsabschluss (Admin)
- [ ] „Monatsabschluss“, „PDF und Excel speichern“: einen Ordner wählen, beide Dateien liegen darin und lassen sich öffnen. Noch einmal: Die ersten sind noch da.

## Fragen
- [ ] „Fragen“ mit der echten KI der Firma: eine Frage nach einer Summe, eine nach einem einzelnen Beleg, danach eine, die sich darauf bezieht. Die Beträge stimmen, und die Belege öffnen sich.
- [ ] Abbrechen, während sie antwortet, dann erneut fragen.

## Alle Belege (Admin)
- [ ] „Alle“ fragt nach Windows Hello. Abbrechen lässt „Meine“ stehen.
- [ ] Ohne eingerichtetes Windows Hello geht es ohne Frage weiter.
- [ ] Nach einem Neustart der App steht wieder „Meine“ da.
