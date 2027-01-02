# Datenschutz bei Groschen

[English](PRIVACY.md)

Stand: 2. Januar 2027. Gilt für die iPhone-App, die Desktop-App für Windows und Mac und den Server.

## Kurz gesagt

Belege gehen nur an den Server, den deine Firma betreibt. Es gibt kein Konto, keine Werbung und keine Auswertung deiner Nutzung. Der Anbieter der Apps betreibt keinen Server für andere und bekommt keine Belege.

## Wer wofür verantwortlich ist

**Deine Firma** betreibt den Server. Sie bestimmt, wer Admin ist, welche KI die Belege liest und wohin gesichert wird. Für alles, was auf dem Server liegt, ist sie verantwortlich. Fragen dazu und Wünsche nach Auskunft oder Löschung gehen an sie.

**Der Anbieter der Apps** ist der Inhaber dieses Repositorys. Er ist über [GitHub Issues](https://github.com/MosesCommitsFraud/groschen/issues) erreichbar. Issues sind öffentlich: Schreib dort nichts Vertrauliches hinein, also keine Belege und keine Codes.

## Was die Apps an den Server schicken

- Den Namen, den du beim Verbinden eingibst, und den Namen deines Geräts.
- Deine Belege: Fotos und Dateien, den Text, den das Gerät darauf erkannt hat, die Werte, die du einträgst oder änderst, und was du diktierst.
- Deine Reisen und deine Antworten auf Rückfragen.

Solange ein Admin dich nicht freigegeben hat, sendet das Gerät keine Belege und bekommt keine.

## Was der Server damit macht

Der Server speichert Personen, Geräte, Belege mit ihren Originalen und Reisen. Zu jedem Gerät merkt er sich, wann es zuletzt verbunden war. Jede Änderung an einem Beleg steht mit Person, Zeit und altem Wert im Verlauf.

**Wer Belege sieht:** du selbst und die Admins deiner Firma. Andere Mitarbeiter sehen deine Belege nicht.

**KI:** Hat deine Firma eine KI eingetragen, gibt der Server den Beleg an sie weiter: Bild und Text, dazu deinen Namen, deine Reisen aus der Zeit und Angaben aus früheren Belegen, damit sie den neuen einordnen kann. Das kann ein eigener Rechner der Firma sein oder ein fremder Dienst. Welcher es ist, weiß deine Firma. Fragst du etwas unter „Fragen“, gibt der Server deine Frage, das bisherige Gespräch und die Angaben zu den Belegen und Reisen weiter, die du sehen darfst, ohne deren Bilder. Admins können nach den Belegen aller fragen; die von Personen, die die KI ausgeschaltet haben, fehlen dabei. Gespräche bleiben nur auf deinem Computer. Die Apps selbst sprechen nie mit einer KI.

**Diktat:** Die Aufnahme geht an den Server und von dort an das Sprachmodell, das deine Firma eingetragen hat. Der Server speichert sie nicht. Im Beleg bleibt nur der Text.

**Sicherung:** Hat deine Firma ein Ziel eingetragen, sichert der Server jede Nacht dorthin. Die Sicherung ist nicht verschlüsselt.

**Wechselkurse:** Der Server ruft Kurse bei der Europäischen Zentralbank ab. Dabei wird nichts über Belege oder Personen übertragen. Die Firma kann das abschalten.

**Aufbewahrung:** Geprüfte Belege bleiben acht Jahre nach dem Ende des Jahres, für das sie zählen. So lange lassen sie sich nicht löschen. Ein gelöschter Beleg, der nie geprüft war, verschwindet nach 30 Tagen endgültig.

## Die Verbindung

Apps und Server verbinden sich verschlüsselt über die Technik [iroh](https://www.iroh.computer). Lesen können die Daten nur dein Gerät und der Server.

Wie die Verbindung zustande kommt, stellt deine Firma am Server ein:

- **Öffentliche Server von iroh** (Grundeinstellung): Sie helfen Gerät und Server, einander zu finden. Dabei sehen sie die IP-Adresse und eine technische Kennung des Geräts. Gibt es keinen direkten Weg, laufen auch die Daten über ein solches Relay. Es kann sie nicht lesen.
- **Eigenes Relay der Firma:** Dann läuft alles nur darüber.
- **Ohne Relay:** Die Verbindung klappt nur im selben Netz wie der Server.

## Neue Versionen

Die Windows-App fragt alle sechs Stunden bei GitHub nach, ob es eine neue Version gibt, und lädt sie von dort. GitHub sieht dabei die IP-Adresse des Computers. Über dich oder deine Belege wird nichts übertragen. Abschalten lässt sich das nicht. Die Mac-App fragt nicht nach. Das iPhone bekommt neue Versionen über den App Store.

## Was auf dem Gerät liegt

**iPhone:** eine Kopie deiner Belege und Reisen, Belege, die noch auf das Senden warten, und deine Einstellungen. Die Kopie ist nicht Teil des iPhone-Backups. Der Schlüssel des Geräts liegt im Schlüsselbund und wird nicht auf ein anderes Gerät übertragen. Für das Widget liegt die offene Summe bereit, außer die App ist gesperrt. Den Text auf Fotos erkennt das iPhone selbst.

**Windows:** Kopie, Einstellungen und Schlüssel liegen im Ordner `%LOCALAPPDATA%\Groschen`. Der Schlüssel ist mit deinem Windows-Konto verschlüsselt. Den Text auf Bildern erkennt Windows auf dem Computer.

**Mac:** Kopie und Einstellungen liegen im Ordner `~/Library/Application Support/Groschen`, der Schlüssel im Schlüsselbund.

Bei Admins, die in der Desktop-App „Alle“ einschalten, liegen dort auch Belege der anderen.

## Zugriffe, um die das Gerät dich fragt

| Zugriff | Wofür |
|---|---|
| Kamera (iPhone) | Belege aufnehmen, Code zum Verbinden scannen |
| Mikrofon | Diktat. Es läuft nur, während du diktierst |
| Face ID (iPhone) | Die App sperren, wenn du das in den Einstellungen einschaltest |
| Mitteilungen (iPhone) | Eine Rückfrage zu einem Beleg melden. Das iPhone bemerkt sie selbst, ein Push-Dienst ist nicht beteiligt |
| Windows Hello oder Touch ID (Desktop) | Als Admin die Belege aller Personen zeigen, wenn das so eingestellt ist |

Du kannst jeden Zugriff ablehnen. Der Rest der App funktioniert weiter.

## Löschen

- **Einen Beleg:** im Beleg unter „Mehr“, dann „Löschen“. Das geht, solange er nicht geprüft ist.
- **Alles auf dem iPhone:** Einstellungen, „Geräte“, „Dieses iPhone trennen“. Die Belege auf dem iPhone und der Schlüssel werden gelöscht, das Gerät wird am Server abgemeldet. Auf dem Server bleiben die Belege.
- **Alles auf dem Computer:** Einstellungen, „Gerät trennen“. Beim Deinstallieren unter Windows fragt Groschen, ob auch die Belege auf dem Computer gelöscht werden sollen.
- **Deine Belege auf dem Server:** Einstellungen auf dem iPhone, „Geräte“, „Alles auf dem Server löschen“. Noch nicht geprüfte Belege und Reisen verschwinden nach 30 Tagen endgültig, und alle deine Geräte werden abgemeldet. Geprüfte Belege bleiben, solange deine Firma sie aufbewahren muss.
- **Alles andere auf dem Server:** Wende dich an deine Firma. Der Anbieter der Apps hat keinen Zugang zu ihrem Server.

## Absturzberichte und App Store

Die Apps enthalten keine Dienste zur Auswertung oder Absturzmeldung. Hast du in iOS erlaubt, Analysedaten mit App-Entwicklern zu teilen, stellt Apple dem Anbieter Absturzberichte und Nutzungszahlen bereit. Das änderst du in den iPhone-Einstellungen unter „Datenschutz & Sicherheit“. Wer die App über TestFlight testet, schickt über Apple außerdem Rückmeldungen und Absturzberichte.

## Wenn du schreibst

Fragen zu den Apps kommen über GitHub Issues. Dafür brauchst du ein Konto bei GitHub. Dein Nutzername und deine Nachricht werden verarbeitet, um zu antworten (Art. 6 Abs. 1 lit. f DSGVO). Beides ist öffentlich. Du kannst deinen Text dort jederzeit ändern oder darum bitten, den Eintrag zu löschen. Für GitHub selbst gilt dessen Datenschutzerklärung.

## Deine Rechte

Du hast das Recht auf Auskunft, Berichtigung, Löschung, Einschränkung der Verarbeitung, Datenübertragbarkeit und Widerspruch. Du kannst dich außerdem bei einer Datenschutzbehörde beschweren. Für deine Belege ist deine Firma zuständig. Der Anbieter der Apps kann sie weder einsehen noch löschen, denn er hat sie nicht.

## Änderungen

Ändern sich die Apps, wird dieser Text angepasst. Frühere Fassungen stehen im [Verlauf auf GitHub](https://github.com/MosesCommitsFraud/groschen/commits/main/docs/PRIVACY.de.md).
