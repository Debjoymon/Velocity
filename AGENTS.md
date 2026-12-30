# Velocity — Agent Instructions

- **Language:** Always reply to the user in **Bengali (বাংলা)**. When the user asks a question or says not to code yet, answer directly before editing files.
- **Token efficiency:** Keep replies concise and high-signal without sacrificing quality. Batch independent tool calls in parallel and read only needed line ranges instead of scanning the entire repo.
- **Handoff workflow:** At the start of a new chat, read `PROJECT_HANDOFF.md` first instead of re-exploring the codebase. After any completed feature, fix, build, or release, always update `PROJECT_HANDOFF.md` automatically without waiting for the user to ask (keep it concise, under 80 lines, repo-relative with no personal usernames/paths or secrets since the repo is public).

## Project & Build Rules
- **Stack:** Pure-Rust native Windows Win32 ComCtl32 v6 + PerMonitorV2 ClearType GUI (`windows-sys 0.59`) paired with a Chrome/Edge MV3 browser extension (`browser-extension/`).
- **No local Rust:** `rustc`/`cargo` are not installed locally; run tests, release builds, and publishing on GitHub Actions (`windows-latest`) via `.github/workflows/build-windows.yml` -> Release `v1.0.0` (`--clobber`). Use `[skip ci]` in docs-only commits.
- **Shell & CLI:** Windows PowerShell 5.1 (use `;`, never `&&` or `||`). Never chain `git` and `gh.cmd` in the same command.
- **Release & live testing safety:**
  - Never modify or save settings inside any installed Internet Download Manager (IDM) instance.
  - Check `%APPDATA%\Velocity\Velocity\config\downloads.json` before stopping a running `Velocity.exe` so active downloads are never killed.
  - Always back up and restore `downloads.json` and `settings.json` during live verification tests.
  - Use UTF-8 without BOM and `ConvertTo-Json -InputObject @($arr)` when writing JSON in PowerShell 5.1.

## Win32 & Engine Invariants
- Never hold `APP.borrow()` or `APP.borrow_mut()` across Win32 calls that dispatch messages synchronously (`DestroyWindow`, `SetWindowTextW` on `EDIT` with `EN_CHANGE`, `MessageBoxW`). Use lock-free thread-local brushes (`BG_BRUSH`, `WHITE_BRUSH`, `TAB_BG_BRUSH`) in `WM_CTLCOLORSTATIC` and guards like `DI_SYNCING` for synced edits.
- Never hold a `std::sync::MutexGuard` across `.await` in `tokio::spawn` tasks.
- Free `GWLP_USERDATA` heap allocations in `WM_NCDESTROY` (not `WM_CLOSE`).
- Keep `src/engine.rs` lock ordering strict: always lock `segs_shared` before `assigned` (and mutate `live_workers` under that lock on worker retirement/exit).
- Cross-process UI testing: use `VirtualAllocEx` + `WriteProcessMemory` for ListView `LVITEM`, and `WM_GETTEXT` (`0x000D`) for reading remote `EDIT` text.
- Font split: `font_ui` (`-14`, `10.5pt Segoe UI`) for Home / Download File Info / Progress; `font_opt` (`-12`, `9pt Segoe UI`) for the 9-tab Options and compact utility dialogs.
