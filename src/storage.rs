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

fn prefs_contains_velocity_extension(raw: &str, ext_path_norm: &str) -> bool {
    if raw.contains("Velocity Integration Module") {
        return true;
    }
    if ext_path_norm.is_empty() {
        return false;
    }
    let low = raw.to_lowercase();
    let escaped_bs = ext_path_norm.replace('\\', "\\\\");
    let fwd_slash = ext_path_norm.replace('\\', "/");
    low.contains(&escaped_bs) || low.contains(&fwd_slash)
}

fn is_extension_installed_in_user_data(user_data_dir: &Path, ext_path_norm: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(user_data_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name != "default" && !name.starts_with("profile ") {
            continue;
        }
        for fname in ["Secure Preferences", "Preferences"] {
            let p = path.join(fname);
            if let Ok(raw) = std::fs::read_to_string(p) {
                if prefs_contains_velocity_extension(&raw, ext_path_norm) {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(windows)]
pub fn is_extension_installed_in_browser(browser: &str) -> bool {
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return false;
    };
    let ext_path_norm = extension_dir().to_string_lossy().to_lowercase();
    let rel = match browser.to_ascii_lowercase().as_str() {
        "chrome" => r"Google\Chrome\User Data",
        "edge" => r"Microsoft\Edge\User Data",
        _ => return false,
    };
    let user_data_dir = PathBuf::from(local).join(rel);
    is_extension_installed_in_user_data(&user_data_dir, &ext_path_norm)
}

#[cfg(not(windows))]
pub fn is_extension_installed_in_browser(_browser: &str) -> bool {
    false
}

pub fn browser_spec(browser: &str) -> Option<(&'static str, &'static str)> {
    match browser.to_ascii_lowercase().as_str() {
        "chrome" => Some(("chrome.exe", "chrome://extensions")),
        "edge" => Some(("msedge.exe", "edge://extensions")),
        _ => None,
    }
}

#[cfg(windows)]
fn find_browser_exe(browser: &str) -> Option<PathBuf> {
    use winreg::enums::*;
    use winreg::RegKey;

    let (exe_name, _) = browser_spec(browser)?;
    let subkey = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}");
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        if let Ok(key) = RegKey::predef(root).open_subkey(&subkey) {
            if let Ok(val) = key.get_value::<String, _>("") {
                let cleaned = val.trim().trim_matches('"');
                let p = PathBuf::from(cleaned);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }

    let rel = match browser.to_ascii_lowercase().as_str() {
        "chrome" => r"Google\Chrome\Application\chrome.exe",
        "edge" => r"Microsoft\Edge\Application\msedge.exe",
        _ => return None,
    };
    for env_key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            let p = PathBuf::from(base).join(rel);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    find_on_path(exe_name)
}

#[cfg(windows)]
mod browser_win32 {
    use std::path::Path;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
        SW_RESTORE,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> HANDLE;
        fn QueryFullProcessImageNameW(
            h_process: HANDLE,
            dw_flags: u32,
            lp_exe_name: *mut u16,
            lpdw_size: *mut u32,
        ) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn AllowSetForegroundWindow(dw_process_id: u32) -> i32;
    }

    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

    struct SearchCtx {
        target_basename_lower: String,
        found: Option<HWND>,
    }

    pub fn window_title(hwnd: HWND) -> String {
        let mut buf = [0u16; 512];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..len as usize])
    }

    fn process_basename_lower(pid: u32) -> Option<String> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size);
            CloseHandle(h);
            if ok == 0 || size == 0 {
                return None;
            }
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            Path::new(&full)
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
        }
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> i32 {
        let ctx = &mut *(lparam as *mut SearchCtx);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut cls = [0u16; 64];
        let clen = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
        if clen <= 0 {
            return 1;
        }
        let cls_name = String::from_utf16_lossy(&cls[..clen as usize]);
        if cls_name != "Chrome_WidgetWin_1" {
            return 1;
        }
        let mut rect: RECT = std::mem::zeroed();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return 1;
        }
        if (rect.right - rect.left) < 300 || (rect.bottom - rect.top) < 200 {
            return 1;
        }
        if window_title(hwnd).trim().is_empty() {
            return 1;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return 1;
        }
        if let Some(base) = process_basename_lower(pid) {
            if base == ctx.target_basename_lower {
                ctx.found = Some(hwnd);
                return 0;
            }
        }
        1
    }

    pub fn find_browser_main_window(exe_basename_lower: &str) -> Option<HWND> {
        let mut ctx = SearchCtx {
            target_basename_lower: exe_basename_lower.to_ascii_lowercase(),
            found: None,
        };
        unsafe {
            EnumWindows(Some(enum_cb), &mut ctx as *mut SearchCtx as LPARAM);
        }
        ctx.found
    }

    fn key_input(vk: u16, scan: u16, flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    pub fn send_url_to_omnibox(hwnd: HWND, url: &str) {
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
        std::thread::sleep(std::time::Duration::from_millis(160));
        if unsafe { GetForegroundWindow() } != hwnd {
            return;
        }

        let ctrl_l = [
            key_input(0x11, 0, 0),
            key_input(0x4C, 0, 0),
            key_input(0x4C, 0, KEYEVENTF_KEYUP),
            key_input(0x11, 0, KEYEVENTF_KEYUP),
        ];
        unsafe {
            SendInput(
                ctrl_l.len() as u32,
                ctrl_l.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(150));

        let mut text_inputs = Vec::with_capacity(url.encode_utf16().count() * 2);
        for cu in url.encode_utf16() {
            text_inputs.push(key_input(0, cu, KEYEVENTF_UNICODE));
            text_inputs.push(key_input(0, cu, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        unsafe {
            SendInput(
                text_inputs.len() as u32,
                text_inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(100));

        let enter = [key_input(0x0D, 0, 0), key_input(0x0D, 0, KEYEVENTF_KEYUP)];
        unsafe {
            SendInput(
                enter.len() as u32,
                enter.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }
}

pub fn open_browser_extensions_page(browser: &str) -> bool {
    if let Ok(dir) = sync_embedded_extension() {
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(dir.to_string_lossy().to_string());
        }
    }

    #[cfg(windows)]
    {
        let Some((exe_name, url)) = browser_spec(browser) else {
            return false;
        };
        let Some(exe_path) = find_browser_exe(browser) else {
            return false;
        };

        let already_running = browser_win32::find_browser_main_window(exe_name).is_some();
        unsafe {
            browser_win32::AllowSetForegroundWindow(0xFFFF_FFFF);
        }

        let mut cmd = std::process::Command::new(&exe_path);
        if already_running {
            cmd.args(["--new-tab", "about:blank"]);
        } else {
            cmd.arg("about:blank");
        }
        if cmd.spawn().is_err() {
            return false;
        }

        let exe_name_owned = exe_name.to_string();
        let url_owned = url.to_string();
        std::thread::spawn(move || {
            let mut hwnd_opt = None;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
            while std::time::Instant::now() < deadline {
                if let Some(h) = browser_win32::find_browser_main_window(&exe_name_owned) {
                    hwnd_opt = Some(h);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            let Some(hwnd) = hwnd_opt else {
                return;
            };
            std::thread::sleep(std::time::Duration::from_millis(if already_running {
                450
            } else {
                900
            }));
            browser_win32::send_url_to_omnibox(hwnd, &url_owned);

            // Safety retry once for slower PCs if still sitting on blank/new tab
            std::thread::sleep(std::time::Duration::from_millis(1200));
            let title_low = browser_win32::window_title(hwnd).to_ascii_lowercase();
            if !title_low.contains("extension")
                && (title_low.contains("about:blank") || title_low.contains("new tab"))
            {
                browser_win32::send_url_to_omnibox(hwnd, &url_owned);
            }
        });

        true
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

#[cfg(windows)]
pub fn set_prevent_system_sleep(active: bool) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    unsafe {
        SetThreadExecutionState(if active {
            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        });
    }
}

#[cfg(not(windows))]
pub fn set_prevent_system_sleep(_active: bool) {}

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

    #[test]
    fn test_browser_spec() {
        assert_eq!(browser_spec("chrome"), Some(("chrome.exe", "chrome://extensions")));
        assert_eq!(browser_spec("Chrome"), Some(("chrome.exe", "chrome://extensions")));
        assert_eq!(browser_spec("edge"), Some(("msedge.exe", "edge://extensions")));
        assert_eq!(browser_spec("firefox"), None);
    }

    #[test]
    fn test_is_extension_installed_in_user_data_scans_profiles() {
        let dir = std::env::temp_dir().join(format!("vel_ext_prof_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let default_dir = dir.join("Default");
        let prof2_dir = dir.join("Profile 2");
        let other_dir = dir.join("System Profile");
        std::fs::create_dir_all(&default_dir).unwrap();
        std::fs::create_dir_all(&prof2_dir).unwrap();
        std::fs::create_dir_all(&other_dir).unwrap();

        let ext_path = r"c:\users\demo\appdata\roaming\velocity\velocity\config\browser-extension";
        std::fs::write(default_dir.join("Secure Preferences"), "{}").unwrap();
        std::fs::write(other_dir.join("Secure Preferences"), "Velocity Integration Module").unwrap();
        assert!(!is_extension_installed_in_user_data(&dir, ext_path));

        std::fs::write(
            prof2_dir.join("Secure Preferences"),
            r#"{"extensions":{"settings":{"abc":{"path":"C:\\Users\\Demo\\AppData\\Roaming\\Velocity\\Velocity\\config\\browser-extension"}}}}"#,
        )
        .unwrap();
        assert!(is_extension_installed_in_user_data(&dir, ext_path));
        assert!(prefs_contains_velocity_extension(
            r#"{"path":"C:/Users/Demo/AppData/Roaming/Velocity/Velocity/config/browser-extension"}"#,
            ext_path
        ));
        assert!(!prefs_contains_velocity_extension("{}", ""));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
