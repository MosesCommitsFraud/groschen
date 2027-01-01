# Groschen

Zuerst `docs/PLAN.md` lesen: was gebaut wird, Meilensteine, was ohne Rückfrage erlaubt ist. Meilensteine der Reihe nach, erledigte Punkte abhaken, den Plan bei Änderungen nachziehen.

## Git
- Ein Branch mit Worktree pro Thema, Pull Request nach `main`, selbst mergen, sobald die CI grün ist. Danach Branch und Worktree löschen. Regelmäßig pushen.
- Keine Claude-Zeilen: kein `Co-Authored-By`, kein „Generated with“. Commits mit der noreply-Adresse aus der lokalen Git-Konfiguration.
- Version mit jedem neuen Stand erhöhen.
- Das Repo ist öffentlich. Keine echten Belege, Firmennamen, Adressen, Zugänge. Lokales gehört in `*.local.md`, `.env*` oder `testbelege/`.
- Keine Namen anderer eigener Projekte oder von Firmen in Code, Texten, Commits und Pull Requests. Übernommener Code wird vollständig umbenannt. Woher er kommt, steht in `NOTIZEN.local.md`.
- Server-Image und Windows-Installer dürfen als Vorabversion veröffentlicht werden. TestFlight und App Store nicht.

## Speicherplatz
- Alle Worktrees bauen in denselben Ordner: `CARGO_TARGET_DIR` auf `target` im Haupt-Checkout setzen.
- Vor jedem Meilenstein und nach großen Builds `df -h /` und `du -sh target` prüfen. Über 10 GB oder unter 20 GB frei: `cargo clean`, nur in diesem Projekt.
- Dev-Profil mit `debug = "line-tables-only"`, Abhängigkeiten ohne Debug-Infos.

## Windows zuerst
- Jeder Pull Request baut und testet auf `windows-latest` und legt Bildschirmfotos der App als Artefakt ab. Ansehen, bevor eine Oberfläche als fertig gilt.
- Was die CI nicht zeigen kann (Windows Hello, Ziehen aus Outlook, Mikrofon), kommt in `docs/WINDOWS-TEST.md`.

## Oberfläche
- Deutsch. Text nur, wo er gebraucht wird. Phosphor-Icons, nie Lucide. Keine Funkel-Symbole für KI.
- Im Simulator beziehungsweise in der laufenden App ansehen, hell und dunkel.
- Icon ist die Münzreihe in `assets/`. Form und Farben nicht ohne Rückfrage ändern.
- Flach und ruhig: keine Zierverläufe, kein Glanz, keine Illustrationen.
