<img src="assets/icon.svg" width="72" height="72" alt="">

# Groschen

[Deutsch](README.de.md)

Expenses by photo. Take a picture of a receipt or share a file, your own AI reads it, and accounting sees everything at a glance.

![Groschen on Windows: an open receipt with image and fields, the list behind it](docs/bilder/windows.png)

> **Still young.** Tested with made-up receipts, not yet in daily use. The current state is in the [plan](docs/PLAN.md). The apps themselves are in German only.

## Installing

1. **Server:** add this repository as a source in a platform for Agent Plugins and install “Groschen”, or start the container with Docker Compose. This is where you enter your own AI.
2. **Code:** the plugin's admin page shows the company code.
3. **Apps:** download the [installer for Windows](https://github.com/MosesCommitsFraud/groschen/releases/latest), put the iPhone app on your own device with `ios/install.sh`, enter the code.

The individual steps are in the [guide](docs/GUIDE.md).

## What it does

- **iPhone:** an overview of your own expenses. New receipts by photo, file, dictation or through “Share” from Mail and other apps.
- **Windows and Mac:** drag in PDFs and images, edit them, add them up. Windows comes first.
- **Admins:** view, check, download and compile everyone's receipts.
- **Server:** one container on your own machine, with its own admin page.

No account and no password: devices are paired with a code. Receipts stay on your own server, which can be reached from anywhere without a VPN or an open port, and any model with an OpenAI-compatible API can read them.

## How it fits together

```mermaid
flowchart LR
  I[iPhone] <-->|iroh, encrypted| S[Groschen server]
  D[Windows and Mac] <-->|iroh, encrypted| S
  V[Admin page] --> S
  S --> K[Your own AI]
  S --> B[(Receipts)]
```

Apps and server share one core written in Rust. The desktop app uses [GPUI](https://www.gpui.rs), the iPhone app SwiftUI.

## License

[MIT](LICENSE) © Moritz Schäfer
