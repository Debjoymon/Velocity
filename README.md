# Velocity Download Manager

A native Windows GUI download manager built in **pure Rust** with a classic IDM-style interface, high-speed **16-connection (up to 32) HTTP Range parallel engine**, dynamic midpoint chunk splitting, live speed limiter, pause/resume, queue scheduler, and full Unicode/Bengali filename support.

## Features
- **Classic Main Window**: Menu bar (`Tasks`, `File`, `Downloads`, `View`, `Help`, `Registration`), custom vector outline toolbar, collapsible Categories tree (`All Downloads`, `Compressed`, `Documents`, `Music`, `Programs`, `Video`, `Unfinished`, `Finished`, `Grabber projects`, `Queues`), and sortable 8-column download table.
- **Download File Info Popup**: Live URL metadata probing, auto category & save path detection, `Remember this path` per category, large file-type icon, `Preview` headers drawer, `Download Later`, `Start Download`, and `Cancel`.
- **Progress Window**: Live percentage window title (`20% filename.zip`), `Download status`, `Speed Limiter`, and `Options on completion` tabs, classic deep-green progress bar, `<< Hide details` toggle, glossy red+blue segmented connection bar, and per-connection table.
- **Options (`Velocity Configuration`)**: Full two-row tabbed configuration dialog including `General` (Windows startup integration, clipboard auto-detect, browser checklist) and `Connection` (default max connections = 16, per-server exceptions table, download limits).
- **Multi-Connection Parallel Engine**: HTTP Range segmentation, dynamic work-stealing midpoint split, lock-free offset writes (`seek_write`), automatic retries, and seamless pause/resume persistence.
- **Browser Integration Bridge**: Local listener on `127.0.0.1:17420` with included Chrome/Edge Manifest V3 extension in `browser-extension/`.

## Optional: Chrome / Edge Browser Extension
1. Open `chrome://extensions` (or `edge://extensions`).
2. Enable **Developer mode**.
3. Click **Load unpacked** and select the `browser-extension` folder.
4. Keep `Velocity.exe` running—browser downloads will automatically open Velocity's **Download File Info** dialog.

## Cloud Build (GitHub Actions)
Push to `main` or manually trigger **Build Windows EXE** from the **Actions** tab to compile and download `Velocity.exe`.
