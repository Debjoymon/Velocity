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

pub fn load_settings() -> AppSettings {
    let path = settings_path();
    if let Ok(data) = std::fs::read_to_string(path) {
        if let Ok(settings) = serde_json::from_str::<AppSettings>(&data) {
            return settings;
        }
    }
    AppSettings::default()
}

pub fn save_settings(settings: &AppSettings) {
    let path = settings_path();
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = std::fs::write(path, json);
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
        let _ = std::fs::write(path, json);
    }
}

#[cfg(windows)]
pub fn set_launch_on_startup(enabled: bool) {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok((key, _)) = hkcu.create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run") {
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let val = format!("\"{}\"", exe.to_string_lossy());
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
                let _ = std::process::Command::new("rundll32.exe")
                    .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                    .spawn();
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
