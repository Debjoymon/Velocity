use crate::model::{AppSettings, DownloadItem, DownloadStatus, ShutdownMode};
use directories::ProjectDirs;
use std::path::{Path, PathBuf};

fn data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("com", "Velocity", "Velocity") {
        let dir = proj.config_dir().to_path_buf();
        let _ = std::fs::create_dir_all(&dir);
        dir
    } else {
        let dir = PathBuf::from("VelocityData");
        let _ = std::fs::create_dir_all(&dir);
        dir
    }
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

pub fn downloads_path() -> PathBuf {
    data_dir().join("downloads.json")
}

pub fn extension_dir() -> PathBuf {
    data_dir().join("browser-extension")
}

pub fn sync_embedded_extension() -> Result<PathBuf, String> {
    let dir = extension_dir();
    let icons_dir = dir.join("icons");
    std::fs::create_dir_all(&icons_dir).map_err(|e| e.to_string())?;

    let text_files: [(&str, &str); 7] = [
        ("manifest.json", include_str!("../browser-extension/manifest.json")),
        ("background.js", include_str!("../browser-extension/background.js")),
        ("content.js", include_str!("../browser-extension/content.js")),
        ("content.css", include_str!("../browser-extension/content.css")),
        ("yt_probe.js", include_str!("../browser-extension/yt_probe.js")),
        ("popup.html", include_str!("../browser-extension/popup.html")),
        ("popup.js", include_str!("../browser-extension/popup.js")),
    ];
    for (name, content) in text_files {
        std::fs::write(dir.join(name), content).map_err(|e| e.to_string())?;
    }

    let icon_files: [(&str, &[u8]); 3] = [
        ("icon16.png", include_bytes!("../browser-extension/icons/icon16.png")),
        ("icon48.png", include_bytes!("../browser-extension/icons/icon48.png")),
        ("icon128.png", include_bytes!("../browser-extension/icons/icon128.png")),
    ];
    for (name, bytes) in icon_files {
        std::fs::write(icons_dir.join(name), bytes).map_err(|e| e.to_string())?;
    }

    Ok(dir)
}

#[cfg(windows)]
pub fn is_extension_installed_in_browser(browser: &str) -> bool {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return false;
    };
    let ext_path_norm = extension_dir().to_string_lossy().to_lowercase();
    let rel = match browser.to_ascii_lowercase().as_str() {
        "chrome" => r"Google\Chrome\User Data\Default",
        "edge" => r"Microsoft\Edge\User Data\Default",
        _ => return false,
    };
    let base = PathBuf::from(local).join(rel);
    for fname in ["Secure Preferences", "Preferences"] {
        let p = base.join(fname);
        if let Ok(raw) = std::fs::read_to_string(p) {
            let low = raw.to_lowercase();
            if raw.contains("Velocity Integration Module")
                || (!ext_path_norm.is_empty() && low.contains(&ext_path_norm.replace('\\', "\\\\")))
            {
                return true;
            }
        }
    }
    false
}

#[cfg(not(windows))]
pub fn is_extension_installed_in_browser(_browser: &str) -> bool {
    false
}

pub fn open_browser_extensions_page(browser: &str) -> bool {
    if let Ok(dir) = sync_embedded_extension() {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(dir.to_string_lossy().to_string());
        }
    }

    #[cfg(windows)]
    {
        let (candidates, url, fallback_cmd) = match browser.to_ascii_lowercase().as_str() {
            "chrome" => (
                vec![
                    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
                ],
                "chrome://extensions",
                "chrome",
            ),
            "edge" => (
                vec![
                    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
                ],
                "edge://extensions",
                "msedge",
            ),
            _ => return false,
        };

        for exe in candidates {
            if Path::new(exe).exists() {
                if std::process::Command::new(exe).arg(url).spawn().is_ok() {
                    return true;
                }
            }
        }
        return std::process::Command::new("cmd")
            .args(["/C", "start", "", fallback_cmd, url])
            .spawn()
            .is_ok();
    }
    #[cfg(not(windows))]
    {
        let _ = browser;
        false
    }
}

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    if let Ok(data) = std::fs::read_to_string(path) {
        if let Ok(settings) = serde_json::from_str::<AppSettings>(&data) {
            return settings;
        }
    }
    AppSettings::default()
}

fn atomic_write_str(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.flush()?;
        let _ = f.sync_all();
    }
    let mut last_err = None;
    for attempt in 0..3 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
            }
        }
    }
    // Fallback if target is transiently locked against rename on Windows
    match std::fs::copy(&tmp, path) {
        Ok(_) => {
            let _ = std::fs::remove_file(&tmp);
            Ok(())
        }
        Err(_) => {
            let _ = std::fs::remove_file(&tmp);
            Err(last_err.unwrap_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::Other, "atomic write failed")
            }))
        }
    }
}

pub fn save_settings(settings: &AppSettings) {
    let path = settings_path();
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = atomic_write_str(&path, &json);
    }
}

pub fn load_downloads() -> Vec<DownloadItem> {
    let path = downloads_path();
    if let Ok(data) = std::fs::read_to_string(path) {
        if let Ok(mut items) = serde_json::from_str::<Vec<DownloadItem>>(&data) {
            // Convert any in-flight downloads from a previous session into Paused so they can resume cleanly
            for item in &mut items {
                if item.status.is_active() {
                    item.status = DownloadStatus::Paused;
                    for seg in &mut item.segments {
                        if !seg.is_complete() {
                            seg.info = "Paused".to_string();
                        }
                    }
                }
                item.transfer_rate_bps = 0.0;
                item.eta_secs = None;
            }
            return items;
        }
    }
    Vec::new()
}

pub fn save_downloads(items: &[DownloadItem]) {
    let path = downloads_path();
    if let Ok(json) = serde_json::to_string_pretty(items) {
        let _ = atomic_write_str(&path, &json);
    }
}

pub fn format_startup_command(exe: &Path) -> String {
    format!("\"{}\" --onboot", exe.to_string_lossy())
}

#[cfg(windows)]
pub fn set_launch_on_startup(enabled: bool) {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") {
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let val = format_startup_command(&exe);
                let _ = key.set_value("Velocity", &val);
            }
        } else {
            let _ = key.delete_value("Velocity");
        }
    }
}

#[cfg(not(windows))]
pub fn set_launch_on_startup(_enabled: bool) {}

pub fn open_file(path: &Path) {
    let _ = open::that(path);
}

pub fn open_folder(path: &Path) {
    #[cfg(windows)]
    {
        if path.exists() {
            let _ = std::process::Command::new("explorer.exe")
                .arg(format!("/select,{}", path.to_string_lossy()))
                .spawn();
            return;
        }
    }
    if let Some(parent) = path.parent() {
        let _ = open::that(parent);
    }
}

pub fn run_completion_power_action(mode: ShutdownMode) {
    #[cfg(windows)]
    {
        match mode {
            ShutdownMode::None => {}
            ShutdownMode::Sleep => {
                #[link(name = "powrprof")]
                extern "system" {
                    fn SetSuspendState(
                        hibernate: u8,
                        force: u8,
                        wakeup_events_disabled: u8,
                    ) -> u8;
                }
                unsafe {
                    SetSuspendState(0, 0, 0);
                }
            }
            ShutdownMode::Hibernate => {
                let _ = std::process::Command::new("shutdown")
                    .args(["/h"])
                    .spawn();
            }
            ShutdownMode::Shutdown => {
                let _ = std::process::Command::new("shutdown")
                    .args(["/s", "/t", "30"])
                    .spawn();
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = mode;
    }
}

#[cfg(windows)]
pub fn read_windows_system_proxy() -> (bool, String, String, String) {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings") {
        let enable: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let server: String = key.get_value("ProxyServer").unwrap_or_default();
        let pac: String = key.get_value("AutoConfigURL").unwrap_or_default();
        let mut host = String::new();
        let mut port = String::new();
        if !server.is_empty() {
            let first = server.split(';').next().unwrap_or(&server);
            let stripped = first.split('=').last().unwrap_or(first);
            if let Some((h, p)) = stripped.rsplit_once(':') {
                host = h.trim().to_string();
                port = p.trim().to_string();
            } else {
                host = stripped.trim().to_string();
            }
        }
        return (enable != 0, host, port, pac);
    }
    (false, String::new(), String::new(), String::new())
}

#[cfg(not(windows))]
pub fn read_windows_system_proxy() -> (bool, String, String, String) {
    (false, String::new(), String::new(), String::new())
}

#[cfg(windows)]
pub fn list_windows_vpn_connections() -> Vec<String> {
    let mut list = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        let pbk = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Network")
            .join("Connections")
            .join("Pbk")
            .join("rasphone.pbk");
        if let Ok(txt) = std::fs::read_to_string(pbk) {
            for line in txt.lines() {
                let t = line.trim();
                if t.starts_with('[') && t.ends_with(']') && t.len() > 2 {
                    list.push(t[1..t.len() - 1].to_string());
                }
            }
        }
    }
    list
}

#[cfg(not(windows))]
pub fn list_windows_vpn_connections() -> Vec<String> {
    Vec::new()
}

#[cfg(windows)]
pub fn play_wav_sound(path: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "winmm")]
    extern "system" {
        fn PlaySoundW(psz_sound: *const u16, hmod: *mut core::ffi::c_void, fdw_sound: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn MessageBeep(u_type: u32) -> i32;
    }

    const SND_ASYNC: u32 = 0x0001;
    const SND_FILENAME: u32 = 0x00020000;
    const SND_NODEFAULT: u32 = 0x0002;

    if path.trim().is_empty() || !Path::new(path.trim()).exists() {
        unsafe {
            MessageBeep(0);
        }
        return;
    }
    let wide: Vec<u16> = OsStr::new(path.trim())
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        PlaySoundW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(not(windows))]
pub fn play_wav_sound(_path: &str) {}

pub fn run_virus_scanner(settings: &AppSettings, downloaded_file: &Path) {
    if !settings.downloads.virus_check_enabled {
        return;
    }
    let exe = settings.downloads.virus_scanner_path.trim();
    if exe.is_empty() {
        return;
    }
    let file_str = downloaded_file.to_string_lossy().to_string();
    let params = settings.downloads.virus_scanner_params.trim();
    let mut cmd = std::process::Command::new(exe);
    if params.is_empty() {
        cmd.arg(&file_str);
    } else if params.contains("%1") {
        for tok in params.split_whitespace() {
            cmd.arg(tok.replace("%1", &file_str));
        }
    } else {
        for tok in params.split_whitespace() {
            cmd.arg(tok);
        }
        cmd.arg(&file_str);
    }
    let _ = cmd.spawn();
}

pub fn bin_dir() -> PathBuf {
    let dir = data_dir().join("bin");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn find_on_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn find_yt_dlp() -> Option<PathBuf> {
    let local = bin_dir().join("yt-dlp.exe");
    if local.is_file() {
        return Some(local);
    }
    find_on_path("yt-dlp.exe")
}

pub fn find_ffmpeg() -> Option<PathBuf> {
    let local = bin_dir().join("ffmpeg.exe");
    if local.is_file() {
        return Some(local);
    }
    find_on_path("ffmpeg.exe")
}

pub async fn ensure_yt_dlp(client: &reqwest::Client) -> Result<PathBuf, String> {
    if let Some(p) = find_yt_dlp() {
        return Ok(p);
    }
    let dir = bin_dir();
    let dest = dir.join("yt-dlp.exe");
    let tmp = dir.join("yt-dlp.exe.tmp");
    let url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";

    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Failed to download yt-dlp: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Failed to download yt-dlp: HTTP {}", resp.status()));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading yt-dlp download: {e}"))?;
    tokio::fs::write(&tmp, &bytes)
        .await
        .map_err(|e| format!("Failed saving yt-dlp: {e}"))?;
    tokio::fs::rename(&tmp, &dest)
        .await
        .map_err(|e| format!("Failed finalizing yt-dlp: {e}"))?;
    Ok(dest)
}

pub async fn ensure_ffmpeg(client: &reqwest::Client) -> Result<PathBuf, String> {
    if let Some(p) = find_ffmpeg() {
        return Ok(p);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let dir = bin_dir();
        let dest = dir.join("ffmpeg.exe");
        let zip_path = dir.join("ffmpeg_tmp.zip");
        let ext_dir = dir.join("ffmpeg_extract");
        let url = "https://github.com/yt-dlp/FFmpeg-Builds/releases/latest/download/ffmpeg-master-latest-win64-gpl.zip";

        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Failed to download ffmpeg: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to download ffmpeg: HTTP {}", resp.status()));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| format!("Failed reading ffmpeg archive: {e}"))?;
        tokio::fs::write(&zip_path, &bytes)
            .await
            .map_err(|e| format!("Failed saving ffmpeg archive: {e}"))?;

        let _ = std::fs::remove_dir_all(&ext_dir);
        let ps_cmd = format!(
            "Expand-Archive -Path '{}' -DestinationPath '{}' -Force; $ff = Get-ChildItem -Path '{}' -Recurse -Filter 'ffmpeg.exe' | Select-Object -First 1; if ($ff) {{ Copy-Item -Path $ff.FullName -Destination '{}' -Force }}",
            zip_path.to_string_lossy().replace('\'', "''"),
            ext_dir.to_string_lossy().replace('\'', "''"),
            ext_dir.to_string_lossy().replace('\'', "''"),
            dest.to_string_lossy().replace('\'', "''"),
        );

        let status = tokio::process::Command::new("powershell")
            .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd])
            .creation_flags(CREATE_NO_WINDOW)
            .status()
            .await
            .map_err(|e| format!("Failed extracting ffmpeg: {e}"))?;

        let _ = std::fs::remove_file(&zip_path);
        let _ = std::fs::remove_dir_all(&ext_dir);

        if status.success() && dest.is_file() {
            return Ok(dest);
        }
        return Err("Could not extract ffmpeg.exe".to_string());
    }
    #[cfg(not(windows))]
    {
        let _ = client;
        Err("Auto ffmpeg install only supported on Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sync_embedded_extension() {
        let dir = sync_embedded_extension().expect("sync_embedded_extension should succeed");
        let manifest = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
        assert!(manifest.contains("Velocity Integration Module"));
        assert!(dir.join("background.js").exists());
        assert!(dir.join("content.js").exists());
        assert!(dir.join("content.css").exists());
        assert!(dir.join("yt_probe.js").exists());
        assert!(dir.join("popup.html").exists());
        assert!(dir.join("popup.js").exists());
        assert!(dir.join("icons").join("icon16.png").metadata().unwrap().len() > 0);
        assert!(dir.join("icons").join("icon48.png").metadata().unwrap().len() > 0);
        assert!(dir.join("icons").join("icon128.png").metadata().unwrap().len() > 0);
    }

    #[test]
    fn test_format_startup_command() {
        let p = Path::new(r"C:\Program Files\Velocity\Velocity.exe");
        assert_eq!(
            format_startup_command(p),
            "\"C:\\Program Files\\Velocity\\Velocity.exe\" --onboot"
        );
    }

    #[test]
    fn test_atomic_write_str() {
        let dir = std::env::temp_dir().join(format!("vel_atomic_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let target = dir.join("downloads.json");
        atomic_write_str(&target, "{\"a\":1}").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "{\"a\":1}");
        assert!(!target.with_extension("json.tmp").exists());
        atomic_write_str(&target, "{\"a\":2,\"b\":true}").unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "{\"a\":2,\"b\":true}");
        assert!(!target.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
