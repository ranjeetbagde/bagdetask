# BagdeTask

**BY BLOCKGENIUS TECHNOLOGY** · *Your PC. Problems Solved.*

One free, open-source app with three doctors for everyday PC problems — plain English, no jargon, nothing uploaded. Built in **Rust** (Tauri: Rust backend + web UI), Windows first.

## The three doctors

- **PC Doctor** — Why is my PC slow? Health score + one-click fixes, a live Task Manager (every running program with CPU %, memory, PID, search, sort, End task), live Performance graphs (CPU / RAM / disk / network), and startup apps you can turn on/off.
- **File Doctor** — File won't delete because a program is using it? Drop it in: BagdeTask names the program holding it (Windows Restart Manager) and lets you stop that program, then delete the file. Also converts files that won't open: Converts JPG/PNG/WEBP/GIF/BMP/TIFF images to JPG/PNG/PDF, lists and extracts ZIP files, reads DOCX as text or HTML, previews text files, checks PDFs, and tells you when a file is lying about its extension. All local — your files never leave your PC. (HEIC conversion is not in V1 yet; the app explains the workaround.)
- **Net Doctor** — Why is my internet slow? Checks PC → Wi-Fi signal → router → internet → DNS and names the culprit in plain English, plus a download speed test.

## Screenshots

| Overview | Processes (Task Manager) |
|---|---|
| ![Overview](docs/screenshots/overview.png) | ![Processes](docs/screenshots/processes.png) |
| **File Doctor (lock hunter)** | **Net Doctor** |
| ![File Doctor](docs/screenshots/file-doctor.png) | ![Net Doctor](docs/screenshots/net-doctor.png) |

## Download (Windows)

Get `BagdeTask_1.1.1_x64-setup.exe` (installer) or `BagdeTask-1.1.1-portable.exe` (no install needed) from the [latest release](https://github.com/ranjeetbagde/bagdetask/releases/latest). Windows may show a SmartScreen warning because the app is not code-signed yet — click **More info → Run anyway**.

## Build from source

Prerequisites: Rust (rustup), Node.js. On Linux also the Tauri system libraries (`libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libgdk-pixbuf-2.0-dev`).

```bash
npm install
npm run dev        # run in development
npm test           # Rust unit tests
npm run build      # build + bundle for your OS
npm run build:win  # Windows build (on Windows, or cross-compile with cargo-xwin + clang/lld/nsis)
```

## Tech

Rust + Tauri 2. System data: `sysinfo` crate plus standard OS tools (`Win32_StartupCommand`/`netsh` on Windows, `nmcli` on Linux) with graceful fallbacks. File conversion in Rust: `image`, `printpdf`, `zip`. Speed test uses Cloudflare's public speed endpoint.

## Privacy

Everything runs locally. The only network use is Net Doctor's ping/DNS checks and the speed test you start yourself.

## Licence

MIT — free and open source. © 2026 BlockGenius Technology (A Unit of Bagde Enterprises).
