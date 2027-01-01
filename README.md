<img src="assets/icon.svg" width="72" height="72" alt="">

# Groschen

Spesen per Foto. Beleg aufnehmen oder Datei teilen, die eigene KI liest ihn aus, die Buchhaltung sieht alles auf einen Blick.

> **In Entwicklung.** Es gibt noch nichts zu installieren. Was entsteht und in welcher Reihenfolge, steht im [Konzept](docs/KONZEPT.md).

## Was es wird

- **iPhone:** Übersicht der eigenen Spesen. Neue Belege per Foto, Datei, Diktat oder über „Teilen“ aus Mail und anderen Apps.
- **Windows und Mac:** PDFs und Bilder hineinziehen, bearbeiten, zusammenrechnen. Windows hat Vorrang.
- **Admins:** Belege aller Personen ansehen, prüfen, herunterladen und zusammenstellen.
- **Server:** ein Container auf dem eigenen Rechner, verwaltet als Plugin in [Talos](https://github.com/MosesCommitsFraud/Talos).

Kein Konto und kein Passwort: Geräte werden per Code gekoppelt. Belege liegen auf dem eigenen Server, und jedes Modell mit OpenAI-kompatibler Schnittstelle kann sie lesen.

## Aufbau

```mermaid
flowchart LR
  I[iPhone] <-->|iroh, verschlüsselt| S[Groschen-Server]
  D[Windows und Mac] <-->|iroh, verschlüsselt| S
  T[Talos] -->|Verwaltung| S
  S --> K[Eigene KI]
  S --> B[(Belege)]
```

Apps und Server teilen sich einen Kern in Rust. Die Desktop-App nutzt [GPUI](https://www.gpui.rs), die iPhone-App SwiftUI. Kopplung, Verbindung und Diktat stammen aus [Mindpalace](https://github.com/MosesCommitsFraud/mindpalace).

## Lizenz

[MIT](LICENSE) © Moritz Schäfer
