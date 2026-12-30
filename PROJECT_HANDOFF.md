# Velocity Download Manager — Project Handoff

Use this document to resume work seamlessly in a new chat without losing any context.

---

## 1. User Preferences & Rules
- **Language:** Always respond to the user in **Bengali (বাংলা)**.
- **Ask first:** When the user asks a question or says not to code yet, answer first before making edits.
- **Do not tamper with IDM:** Never modify or save settings inside the user's live installed **Internet Download Manager 6.43** (`C:\Program Files (x86)\Internet Download Manager\IDMan.exe`).

---

## 2. Project Paths & GitHub
- **Local Project Root:** `C:\Users\Debashis\.gemini\antigravity\scratch\velocity` *(recommended active workspace)*
- **Private GitHub Repo:** `https://github.com/Debjoymon/Velocity` (branch `main`, latest code commit `d140f4e`)
- **GitHub Release:** `https://github.com/Debjoymon/Velocity/releases/tag/v1.0.0` (`Velocity.exe` + `Velocity-Windows-x64.zip`)
- **Local Built Binary:** `C:\Users\Debashis\.gemini\antigravity\scratch\velocity\dist\Velocity.exe` (`5,754,368` bytes)
- **Latest Successful Actions Run:** `https://github.com/Debjoymon/Velocity/actions/runs/52555829816` (commit `d140f4e`)
- **Auto-Extracted Extension Dir:** `%APPDATA%\Velocity\Velocity\config\browser-extension\` (10 files, manifest `v1.2.0`)
- **YouTube/Stream Tools Dir:** `%APPDATA%\Velocity\Velocity\config\bin\` (`yt-dlp.exe` + `ffmpeg.exe`, downloaded automatically on first HD YouTube / stream download)
- **Config & Downloads JSON:** `%APPDATA%\Velocity\Velocity\config\settings.json` and `downloads.json`

---

## 3. Environment & Build Rules
- **OS / Shell:** Windows, PowerShell 5.1 (do NOT use `&&` or `||`; use `;`).
- **No local Rust:** `rustc`/`cargo` are NOT installed locally. All tests and release builds run on GitHub Actions (`windows-latest`) via `.github/workflows/build-windows.yml` (~2m 30s with warm Cargo cache).
- **Release Publishing:** GitHub Actions artifact storage quota is exhausted on `Debjoymon`, so the workflow uploads `dist\Velocity.exe` and `Velocity-Windows-x64.zip` directly to GitHub Release `v1.0.0` with `--clobber`.
- **Git & `gh` CLI:** Never chain `git` and `gh.cmd` on the same command line. Invoke `gh` via:
  ```powershell
  & "C:\Users\Debashis\.gemini\config\plugins\github\skills\github\scripts\gh.cmd" ...
  ```
- **Screenshots:** Windows lock screen may block `CopyFromScreen`. Use Win32 `PrintWindow($hwnd, $hdc, 2)` cropped via `DwmGetWindowAttribute($hwnd, 9, ...)` (`DWMWA_EXTENDED_FRAME_BOUNDS`) for crisp, borderless window captures.
- **Rust Win32 Safety Rules (learned from real crashes):**
  - **NEVER** call `APP.borrow()` inside `WM_CTLCOLORSTATIC` — always use the lock-free thread-local `BG_BRUSH`, `WHITE_BRUSH`, or `TAB_BG_BRUSH` (defined in `src/ui/state.rs`). Calling `ShowWindow`/`SetWindowTextW`/`EnableWindow` while holding `APP.borrow_mut()` synchronously triggers `WM_CTLCOLORSTATIC` and causes a `RefCell` double-borrow abort (`0xc0000409`).
  - **NEVER** hold a `std::sync::MutexGuard` across `.await` in `tokio::spawn` tasks.
  - **UI Font Split:** `font_ui` (`-14`, `10.5pt Segoe UI`) / `font_bold` (`-15`) are used for Home, Download File Info, and Progress windows. `font_opt` (`-12`, `9pt Segoe UI`) / `font_opt_bold` (`-13`) are kept for the pixel-verified 9-tab Options dialog and compact utility dialogs (`Add URL`, `Complete`, `Scheduler`, `ExtSetup`, `Batch`).

---

## 4. Architecture & Key Files
- `Cargo.toml` — Pure Rust, `windows-sys 0.59`, `tokio` (with `process`), `reqwest` (`rustls-tls`), `serde`, `winreg`, `arboard`, `rfd`, `directories`, `open`, `uuid`, `chrono`.
- `src/model.rs` — Data models (`DownloadItem` incl. `yt_watch_url`/`yt_height`/`yt_audio_only`/`yt_itag`, `GeneralSettings` incl. `main_win_w/h` & `hide_ext_setup_on_startup`, all 9 Options structs).
- `src/storage.rs` — Persistence, Windows startup/proxy/VPN helpers, WAV sound playback (`PlaySoundW`), virus scanner runner, embedded 10-file extension auto-extractor (`sync_embedded_extension()`), Chrome/Edge extension detector, and `ensure_yt_dlp()` / `ensure_ffmpeg()`.
- `src/engine.rs` — 16/32-thread HTTP Range parallel engine with work-stealing midpoint splits, live Speed Limiter, proxy modes (`None`/`System`/`PAC`/`Manual` HTTP/SOCKS5), retries, plus `run_ytdlp_download_job()` for YouTube HD/Audio & `.m3u8`/`.mpd` streams with live `VEL|...` progress parsing.
- `src/bridge.rs` — Localhost HTTP bridge (`127.0.0.1:17420`) with full `Content-Length` reader (2 MB cap): `GET /ping`, `GET /config`, `POST /capture` (with cookies/referer/UA + YouTube metadata), `POST /capture-batch`, plus clipboard watcher.
- `src/ui/state.rs` — Thread-local `APP`, `BG_BRUSH`, `WHITE_BRUSH`, `TAB_BG_BRUSH`, UI state structs, zero-flicker diff caches (`last_list_rows`, `ProgressWinState::last_*`).
- `src/ui/win32_util.rs` — Font/control helpers, `center_rect()`, `bring_window_to_front()` (top-level focus popup over browsers), `sanitize_filename_basename()`.
- `src/ui/raster.rs` — 4×-supersampled pastel IDM-style toolbar icons (`36×36`), tree/file icons, and 9 Options tab header icons (`32×32`).
- `src/ui/main_win.rs` — Home window (`1220×640` default, remembers resized size, `WM_SETREDRAW` + in-place cell diffing = zero flicker).
- `src/ui/download_info_win.rs` — `Download File Info` (`680×336`, Preview `468`, unowned front-popup, `[+]` category add, YouTube metadata bypasses HTML probe so filename/size/Video icon stay exact).
- `src/ui/progress_win.rs` — `Download Progress` (`680×556`, collapsed `314`, unowned front-popup, zero-flicker in-place segment updates, glossy blue/red segbar, Speed Limiter & Options on completion tabs).
- `src/ui/options_win.rs` — Exact IDM 6.43 9-tab Configuration dialog (`452×560`, `#F9F9F9` tab interior).
- `src/ui/extra_wins.rs` — `Add URL`, `Download Complete`, `Scheduler`, `Install Velocity Browser Extension (Chrome & Edge)`, and `Download All Links with Velocity` Batch dialog.
- `browser-extension/` (MV3 `v1.2.0`, 10 files):
  - `manifest.json`, `icons/icon{16,48,128}.png`
  - `background.js` — Cookies + Referer + UA capture, sync `downloads.pause()` on `onCreated`, `onDeterminingFilename` fallback, 4s dedup, right-click menus (`Download with Velocity`, `Download all links with Velocity`), `webRequest` media sniffer, per-tab `ytMedia` store.
  - `yt_probe.js` — `MAIN`-world YouTube Watch & Shorts player response extractor + `/youtubei/v1/player` fetch hook (`4K`/`2K`/`1080p`/`720p`/`480p`/`360p`/`240p`/`144p` + `Audio M4A/WebM` with accurate sizes + fallback presets).
  - `content.js` & `content.css` — Shadow DOM IDM-style floating `"Download this video"` bar + resolution dropdown, plus Layer 1 direct `<a href>` click interceptor.
  - `popup.html` & `popup.js` — Status, toggles, `Download all links on page`, and live YouTube resolutions / detected media list.

---

## 5. Completed Work (Git History Highlights)
- `d140f4e` — IDM-style floating video bar + YouTube multi-resolution probe (`yt_probe.js`, MV3 `v1.2.0`) + built-in `yt-dlp`/`FFmpeg` engine with live progress.
- `86f1049` — Enlarged Home (`1220×640`), Download Info (`680×336`), Progress (`680×556`), `10.5pt Segoe UI`, zero-flicker in-place updates, front-popup windows, Layer 1 link-click interceptor & sync `downloads.pause()`.
- `6745587` — Eliminated remaining `WM_CTLCOLORSTATIC` `RefCell` panics & fixed ExtSetup dialog layout.
- `fdb1e19` / `244a49c` — Chrome & Edge extension auto-extract + 1-click installer, cookies/referer/UA capture, right-click menus, native Batch Links dialog, floating video bar.
- `54f48c2` / `c9fafac` / `d733bd7` — Exact IDM 6.43 9-tab Options dialog (`#F9F9F9` interior, full functionality).
- `f286666` — Pure native Win32 Main Window at 100% visual parity with IDM 6.43.

---

## 6. Known User Environment Note
- On the user's primary PC, Chrome's `Secure Preferences` also had an old extension at `G:\velocity-extension\velocity-extension` AND the official **IDM Integration Module** (`ngpampappnmepgilojfohadhhmbhlaek`). Remind them if needed to remove the old extension and temporarily disable IDM's extension while testing Velocity in Chrome.
- The user also uses `Velocity.exe` + the extension on another PC (via GitHub Release `v1.0.0`).

---

## 7. Remaining Optional IDM Features (Backlog)
1. **System Tray Icon & Background Run:** Minimize/close to tray so Velocity keeps catching browser downloads.
2. **Single Instance Lock:** Launching `Velocity.exe` a second time focuses the existing window.
3. **Manual Batch Download (`Tasks → Add batch download`):** Numeric/wildcard ranges (`file[01-50].zip`).
4. **Drag & Drop + Floating Drop Target:** Drop links onto Velocity or a tiny floating target.
5. **Refresh Download Address & Properties Dialog:** Update expired URLs and inspect full download details.
6. **Site Grabber Wizard (`Grabber projects`):** Scan a site to batch-download images/videos/PDFs.
7. **Expanded Scheduler & Global Speed Limiter Toggle:** Full Queue item list & toolbar/menu global speed limit toggle.
8. **Windows Setup Installer (`VelocitySetup.exe`):** Installs to `Program Files` with shortcuts and uninstaller.
