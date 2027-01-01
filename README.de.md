<img src="assets/icon.svg" width="72" height="72" alt="">

# Groschen

[English](README.md)

Spesen per Foto. Beleg aufnehmen oder Datei teilen, die eigene KI liest ihn aus, die Buchhaltung sieht alles auf einen Blick.

![Groschen unter Windows: ein geöffneter Beleg mit Bild und Feldern, dahinter die Liste](docs/bilder/windows.png)

> **Noch jung.** Mit erfundenen Belegen getestet, im Alltag noch nicht. Der Stand steht im [Plan](docs/PLAN.de.md).

## Installieren

1. **Server:** dieses Repository in einer Plattform für Agent Plugins als Quelle eintragen und „Groschen“ installieren, oder den Container mit Docker Compose starten. Dort wird die eigene KI eingetragen.
2. **Code:** Die Verwaltungsseite des Plugins zeigt den Firmencode.
3. **Apps:** den [Installer für Windows](https://github.com/MosesCommitsFraud/groschen/releases/latest) laden, die iPhone-App mit `ios/install.sh` aufs eigene Gerät bringen, Code eingeben.

Die einzelnen Schritte stehen in der [Kurzanleitung](docs/GUIDE.de.md).

## Was es kann

- **iPhone:** Übersicht der eigenen Spesen. Neue Belege per Foto, Datei, Diktat oder über „Teilen“ aus Mail und anderen Apps.
- **Windows und Mac:** PDFs und Bilder hineinziehen, bearbeiten, zusammenrechnen. Windows hat Vorrang.
- **Admins:** Belege aller Personen ansehen, prüfen, herunterladen und zusammenstellen.
- **Server:** ein Container auf dem eigenen Rechner, mit eigener Verwaltungsseite.

Kein Konto und kein Passwort: Geräte werden per Code gekoppelt. Belege liegen auf dem eigenen Server, der auch unterwegs ohne VPN und offenen Port erreichbar ist, und jedes Modell mit OpenAI-kompatibler Schnittstelle kann sie lesen.

## Aufbau

```mermaid
flowchart LR
  I[iPhone] <-->|iroh, verschlüsselt| S[Groschen-Server]
  D[Windows und Mac] <-->|iroh, verschlüsselt| S
  V[Verwaltungsseite] --> S
  S --> K[Eigene KI]
  S --> B[(Belege)]
```

Apps und Server teilen sich einen Kern in Rust. Die Desktop-App nutzt [GPUI](https://www.gpui.rs), die iPhone-App SwiftUI.

## Lizenz

[MIT](LICENSE) © Moritz Schäfer
