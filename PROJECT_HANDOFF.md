# Velocity Download Manager — Project Handoff

Compact status snapshot for resuming work in a new chat with minimal tokens. Keep under 80 lines; no personal paths or secrets (public repo).

## 1. Current Status
- **Repository:** `https://github.com/Debjoymon/Velocity` (Public, branch `main`)
- **Latest Code Commit:** `458665f` (Actions run `52721667665`, 41/41 tests + build + Authenticode signing passed)
- **Release:** `https://github.com/Debjoymon/Velocity/releases/tag/v1.0.0` (`Velocity.exe` signed + `Velocity-Windows-x64.zip`)
- **Latest Binary:** `dist/Velocity.exe` (`6,197,624` bytes, SHA-256 prefix `fba9213998d5`)
- **Browser Extension:** MV3 **`v1.2.4`** (`browser-extension/`, 10 files), auto-extracted on launch to `%APPDATA%\Velocity\Velocity\config\browser-extension\`
- **Config & Tools:** `%APPDATA%\Velocity\Velocity\config\{settings.json, downloads.json, bin\{yt-dlp.exe, ffmpeg.exe}}`
- **Microsoft Store Branch:** `microsoft-store` (`60d2a07`, Actions run `52732452525`, 35/35 tests + `Velocity-Store-x64.msix` `2,519,917` bytes artifact; zero `yt-dlp`/FFmpeg/`yt_*`/social-bar/updater refs, `launch_on_startup: false`).

## 2. Module Map
- `src/main.rs` — Entry point, PerMonitorV2 DPI, single-instance lock, `--onboot`, scoped `Ctrl+F`.
- `src/model.rs` — `DownloadItem` (unique `.<id8>.vdm.part` with legacy fallback, YouTube fields), search, all 9 Options structs, updater/limiter/scheduler models.
- `src/engine.rs` — HTTP/1.1 16/32-thread Range engine, 256 KB per-worker write buffer (200ms slow-net flush, truncated-end safe), flush-only `segs_shared` locking, NTFS sparse files (`FSCTL_SET_SPARSE`), staggered ramp-up (60ms first 4, 200ms rest), `Retry-After` + atomic `429`/`503` worker retirement, 30s read/chunk timeouts, `Accept-Encoding: identity`, EMA speed/ETA smoothing, `restart_or_resume()`, upfront disk-space checks, auto-retry, proxy/auth, `yt-dlp`/`FFmpeg` runner with `%` escaping & dynamic `--concurrent-fragments` (≤16).
- `src/storage.rs` — Atomic JSON saves, startup registry (`--onboot`), system sleep prevention (`SetThreadExecutionState`), `SetSuspendState` Sleep, Chrome/Edge `SendInput` extensions page opener, embedded extension sync, WAV sound & virus scanner, `yt-dlp`/`FFmpeg` auto-download.
- `src/bridge.rs` — Localhost bridge `127.0.0.1:17420` (5s timeout, strict `Origin` allowlist, `/ping` returns `BUILD_VERSION`, `/config`, `/capture`, `/capture-batch`) + clipboard watcher.
- `src/updater.rs` — Token-free GitHub `/releases/latest` (fallback `/tags/v1.0.0`) auto-updater with SHA-256 verification and UTF-8 self-replace script.
- `src/ui/state.rs` — Thread-local `APP` + lock-free brushes, queue pump & Scheduler stop pause, `apply_refreshed_address()` using `restart_or_resume()`.
- `src/ui/main_win.rs` — IDM-parity Home (`1220×640`), System Tray (Close-to-Tray), graceful `WM_CLOSE` flush, multi-select, search bar, Speed Limiter badge, safe `DestroyWindow` & completion ordering.
- `src/ui/download_info_win.rs` — `Download File Info` (`680×336`), two-way synced save path preserving user edits across probes, edited URL metadata reset.
- `src/ui/progress_win.rs` — `Download Progress` (`680×556`), zero-flicker in-place segment updates, glossy bar, `WM_NCDESTROY` cleanup, Speed Limiter & completion tabs.
- `src/ui/options_win.rs` — Exact IDM 6.43 9-tab Configuration dialog (`452×560`).
- `src/ui/extra_wins.rs` — `Add URL`, `Complete`, `Scheduler`, `Extension Setup`, `Batch Links`, `Properties`, `Refresh Download Address`, `Global Speed Limiter`, `Auto-Updater`.
- `src/ui/raster.rs` & `src/ui/win32_util.rs` — 4×-supersampled pastel icons, font/control/focus helpers.
- `browser-extension/` — `manifest.json` (`v1.2.4`), `background.js` (cookies/referer/UA, sync pause, `skipDedup: true` on downloads/context menu, HTML MIME guard, offline cooldown, `webRequest` sniffer), `yt_probe.js` (Watch/Shorts resolutions), `content.js`/`content.css` (Shadow DOM video bar for YouTube, Facebook, Instagram, TikTok & X, no HTML link hijack), `popup.{html,js}`.

## 3. Completed Features & Hardening
- Native Win32 IDM 6.43 UI parity, all 9 Options tabs, 16/32-thread parallel + work-stealing engine.
- Chrome/Edge MV3 extension (`v1.2.4`) + cookies/referer/UA + right-click menus + Batch Links + YouTube Watch/Shorts & FB/IG/TikTok/X floating video bar + auto `yt-dlp`/`FFmpeg` (with Netscape cookiejar & platform labels).
- System Tray (Close-to-Tray) + Single-Instance Lock + Windows Startup (`--onboot`) + screen-off download support (`SetThreadExecutionState`).
- Refresh Download Address, Properties, Multi-Select, Search (`Ctrl+F`), Global Speed Limiter, Auto-Retry, token-free In-App Auto-Updater.
- Hardened: `200 OK`/Range mismatch guard, atomic JSON writes, `Origin` allowlist, Chrome/Edge reliable extensions opener & multi-profile extension detection, save-path edit preservation, NTFS sparse files + 256 KB write buffer + flush-only locking + `429` ramp-up/atomic worker retirement, HTTP/1.1 + 30s timeouts + `identity`, graceful exit flush, unique `.<id8>.vdm.part` paths, `restart_or_resume()` race fix, single-connection disk check, `yt-dlp` `%` escaping, edited URL metadata clear, `WM_NCDESTROY` cleanup, Scheduler stop pause, completion shutdown ordering, no HTML landing-page hijack, `skipDedup` fix, optional CI Authenticode signing (`WINDOWS_CERT_PFX_BASE64` + `WINDOWS_CERT_PASSWORD`).

## 4. Remaining Optional IDM Backlog
1. Drag & Drop + Floating Drop Target.
2. YouTube Playlist / Subtitles / 1-click `yt-dlp` updater.
3. Manual Batch Download (`Tasks → Add batch download` with `[01-50]` / `[a-z]` wildcards).
4. Advanced multi-tab Scheduler & custom Queue ordering.
5. Import URLs (`.txt` / `.ef2`).
6. Site Grabber (`Grabber projects`).
7. Windows Setup Installer (`VelocitySetup.exe`).
