# Microsoft Store Submission Guide (`microsoft-store` branch)

This branch produces a Microsoft Store–compliant MSIX package (`Velocity-Store-x64.msix`) of Velocity Download Manager:
- Multi-connection HTTP/HTTPS download manager (up to 32 Range threads, pause/resume, scheduler, speed limiter, browser extension for HTTP/HTTPS file capture).
- **Disabled for Store policy & DRM compliance:** `yt-dlp`, FFmpeg auto-download, YouTube/Facebook/Instagram/TikTok/X social video downloading, HLS/DASH (`.m3u8`/`.mpd`) stream capture, the floating social video panel, and the external GitHub self-updater.
- Updates are managed automatically by the Microsoft Store.
- `launch_on_startup` defaults to `false` so first launch does not silently write to the Windows startup registry key.

## 1. Replace 3 Partner Center Values in `msix/AppxManifest.xml`
After creating your app reservation in **Microsoft Partner Center → Apps and games → New product → MSIX or PWA app → Product management → Product identity**, replace these three placeholders in `msix/AppxManifest.xml`:

1. `Identity Name` → replace `REPLACE-WITH-PARTNER-CENTER-IDENTITY-NAME`
2. `Identity Publisher` → replace `CN=REPLACE-WITH-PARTNER-CENTER-PUBLISHER`
3. `Properties PublisherDisplayName` → replace `REPLACE-WITH-PARTNER-CENTER-PUBLISHER-DISPLAY-NAME`

## 2. Build & Download `Velocity-Store-x64.msix`
1. Push your updated `msix/AppxManifest.xml` to the `microsoft-store` branch.
2. Open **GitHub → Actions → Build Microsoft Store MSIX** and wait for the run to succeed.
3. Download the **`Velocity-Store-x64`** workflow artifact and extract `Velocity-Store-x64.msix`.

## 3. Submit to Microsoft Partner Center
1. Create a submission in Partner Center and upload **`Velocity-Store-x64.msix`** under **Packages** (Microsoft Store automatically signs the final distributed package for you — no paid EV/OV code-signing certificate is required).
2. Set your **Privacy Policy URL** to the hosted raw/page URL of `PRIVACY.md` in your repository.
3. Under **Notes for certification**, briefly note that `runFullTrust` is required because Velocity is a native Win32 Rust desktop download manager that saves user-chosen HTTP/HTTPS files to disk and listens locally on `127.0.0.1:17420` for optional browser download handoff.
4. Set your desired price (e.g., `$1.99` USD) and optional free trial duration under **Pricing and availability**, then submit for certification.
