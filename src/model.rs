use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub const DEFAULT_CATEGORIES: &[&str] = &[
    "Compressed",
    "Documents",
    "Music",
    "Programs",
    "Video",
    "General",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadStatus {
    Queued,
    Connecting,
    Downloading,
    Paused,
    Complete,
    Error(String),
}

impl DownloadStatus {
    pub fn display_text(&self, downloaded: u64, total_size: Option<u64>) -> String {
        match self {
            DownloadStatus::Queued => "Queued".to_string(),
            DownloadStatus::Connecting => "Connecting...".to_string(),
            DownloadStatus::Downloading => {
                if let Some(total) = total_size {
                    if total > 0 {
                        let pct = (downloaded as f64 / total as f64 * 100.0).min(100.0);
                        return format!("{pct:.2}%");
                    }
                }
                "Receiving...".to_string()
            }
            DownloadStatus::Paused => {
                if let Some(total) = total_size {
                    if total > 0 {
                        let pct = (downloaded as f64 / total as f64 * 100.0).min(100.0);
                        return format!("{pct:.2}%");
                    }
                }
                "Paused".to_string()
            }
            DownloadStatus::Complete => "Complete".to_string(),
            DownloadStatus::Error(msg) => format!("Error: {msg}"),
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, DownloadStatus::Connecting | DownloadStatus::Downloading)
    }

    pub fn is_unfinished(&self) -> bool {
        !matches!(self, DownloadStatus::Complete)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentProgress {
    pub id: usize,
    pub start: u64,
    pub end: u64,
    pub downloaded: u64,
    pub info: String,
}

impl SegmentProgress {
    pub fn len(&self) -> u64 {
        if self.end >= self.start {
            self.end - self.start + 1
        } else {
            0
        }
    }

    pub fn is_complete(&self) -> bool {
        self.downloaded >= self.len() && self.len() > 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShutdownMode {
    None,
    Sleep,
    Hibernate,
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompletionOptions {
    pub show_complete_dialog: bool,
    pub open_file: bool,
    pub open_folder: bool,
    pub exit_app: bool,
    pub shutdown_mode: ShutdownMode,
}

impl Default for CompletionOptions {
    fn default() -> Self {
        Self {
            show_complete_dialog: true,
            open_file: false,
            open_folder: false,
            exit_app: false,
            shutdown_mode: ShutdownMode::None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedLimitConfig {
    pub enabled: bool,
    pub max_kb_per_sec: u64,
    pub remember_for_file: bool,
}

impl Default for SpeedLimitConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_kb_per_sec: 512,
            remember_for_file: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: Uuid,
    pub url: String,
    pub final_url: Option<String>,
    pub file_name: String,
    pub save_path: PathBuf,
    pub category: String,
    pub description: String,
    pub total_size: Option<u64>,
    pub downloaded: u64,
    pub status: DownloadStatus,
    pub resume_capable: bool,
    #[serde(skip)]
    pub transfer_rate_bps: f64,
    #[serde(skip)]
    pub eta_secs: Option<u64>,
    pub last_try: DateTime<Local>,
    pub queue_name: Option<String>,
    pub segments: Vec<SegmentProgress>,
    pub speed_limit: SpeedLimitConfig,
    pub completion_opts: CompletionOptions,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub auth_user: Option<String>,
    pub auth_pass: Option<String>,
}

impl DownloadItem {
    pub fn percent(&self) -> f32 {
        match self.total_size {
            Some(total) if total > 0 => (self.downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32,
            _ => {
                if self.status == DownloadStatus::Complete {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }

    pub fn part_path(&self) -> PathBuf {
        let mut os = self.save_path.as_os_str().to_os_string();
        os.push(".vdm.part");
        PathBuf::from(os)
    }

    pub fn window_title(&self) -> String {
        if self.status == DownloadStatus::Complete {
            return format!("100% {}", self.file_name);
        }
        if let Some(total) = self.total_size {
            if total > 0 {
                let pct = ((self.downloaded as f64 / total as f64) * 100.0).floor().clamp(0.0, 99.0) as u32;
                return format!("{pct}% {}", self.file_name);
            }
        }
        self.file_name.clone()
    }

    pub fn last_try_short(&self) -> String {
        self.last_try.format("%b %d %H:%M").to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerException {
    pub server: String,
    pub max_connections: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteLogin {
    pub site: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DuplicateAction {
    AutoRename,
    Overwrite,
    Ask,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralSettings {
    pub launch_on_startup: bool,
    pub auto_clipboard_download: bool,
    pub browser_integration_enabled: bool,
    pub bridge_port: u16,
    pub captured_browsers: Vec<(String, bool)>,
    pub prevent_keys: String,
    pub force_keys: String,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            launch_on_startup: true,
            auto_clipboard_download: false,
            browser_integration_enabled: true,
            bridge_port: 17420,
            captured_browsers: vec![
                ("Apple Safari".to_string(), true),
                ("Google Chrome".to_string(), true),
                ("Internet Explorer".to_string(), true),
                ("Microsoft Edge".to_string(), true),
                ("Microsoft Edge Legacy".to_string(), true),
                ("Mozilla Firefox".to_string(), true),
                ("Opera".to_string(), true),
            ],
            prevent_keys: "Alt".to_string(),
            force_keys: "Ins".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionSettings {
    pub default_max_conn: u32,
    pub exceptions: Vec<ServerException>,
    pub download_limits_enabled: bool,
    pub limit_mb: u64,
    pub limit_hours: u32,
    pub show_limit_warning: bool,
}

impl Default for ConnectionSettings {
    fn default() -> Self {
        Self {
            default_max_conn: 16,
            exceptions: Vec::new(),
            download_limits_enabled: false,
            limit_mb: 200,
            limit_hours: 5,
            show_limit_warning: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTypesSettings {
    pub capture_extensions: String,
    pub category_extensions: HashMap<String, Vec<String>>,
}

impl Default for FileTypesSettings {
    fn default() -> Self {
        let mut category_extensions = HashMap::new();
        category_extensions.insert(
            "Compressed".to_string(),
            vec!["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "z", "arj", "lzh", "r0*", "r1*", "ace"]
                .into_iter()
                .map(String::from)
                .collect(),
        );
        category_extensions.insert(
            "Documents".to_string(),
            vec!["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "rtf", "epub", "mobi", "csv", "odt", "ods"]
                .into_iter()
                .map(String::from)
                .collect(),
        );
        category_extensions.insert(
            "Music".to_string(),
            vec!["mp3", "wav", "flac", "aac", "ogg", "m4a", "wma", "opus", "mid", "aiff"]
                .into_iter()
                .map(String::from)
                .collect(),
        );
        category_extensions.insert(
            "Programs".to_string(),
            vec!["exe", "msi", "msix", "appx", "iso", "img", "dmg", "pkg", "deb", "rpm", "apk", "bin", "bat", "cmd", "ps1"]
                .into_iter()
                .map(String::from)
                .collect(),
        );
        category_extensions.insert(
            "Video".to_string(),
            vec!["mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpg", "mpeg", "ts", "3gp", "vob"]
                .into_iter()
                .map(String::from)
                .collect(),
        );

        Self {
            capture_extensions: "3GP 7Z AAC ACE AIF APK ARJ ASF AVI BIN BZ2 EXE GZ GZIP IMG ISO LZH M4A M4V MKV MOV MP3 MP4 MPA MPE MPEG MPG MSI MSU OGG OGV PDF PLJ PPS PPT PPTX QT R0* R1* RA RAR RM RMVB SEA SIT SITX TAR TIF TIFF WAV WMA WMV Z ZIP"
                .to_string(),
            category_extensions,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveToSettings {
    pub category_dirs: HashMap<String, PathBuf>,
    pub temp_dir: PathBuf,
    pub remember_category_paths: HashMap<String, bool>,
    pub recent_save_paths: Vec<String>,
}

impl Default for SaveToSettings {
    fn default() -> Self {
        let base_downloads = directories::UserDirs::new()
            .and_then(|u| u.download_dir().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("Downloads"));

        let mut category_dirs = HashMap::new();
        category_dirs.insert("Compressed".to_string(), base_downloads.join("Compressed"));
        category_dirs.insert("Documents".to_string(), base_downloads.join("Documents"));
        category_dirs.insert("Music".to_string(), base_downloads.join("Music"));
        category_dirs.insert("Programs".to_string(), base_downloads.join("Programs"));
        category_dirs.insert("Video".to_string(), base_downloads.join("Video"));
        category_dirs.insert("General".to_string(), base_downloads.clone());

        let mut remember_category_paths = HashMap::new();
        for cat in DEFAULT_CATEGORIES {
            remember_category_paths.insert((*cat).to_string(), true);
        }

        let temp_dir = std::env::temp_dir().join("VelocityTemp");

        Self {
            category_dirs,
            temp_dir,
            remember_category_paths,
            recent_save_paths: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadsBehaviorSettings {
    pub show_start_dialog: bool,
    pub show_complete_dialog: bool,
    pub duplicate_action: DuplicateAction,
}

impl Default for DownloadsBehaviorSettings {
    fn default() -> Self {
        Self {
            show_start_dialog: true,
            show_complete_dialog: true,
            duplicate_action: DuplicateAction::AutoRename,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProxySettings {
    pub enabled: bool,
    pub proxy_url: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoundsSettings {
    pub enabled: bool,
    pub play_on_complete: bool,
    pub play_on_error: bool,
}

impl Default for SoundsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            play_on_complete: true,
            play_on_error: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerSettings {
    pub max_concurrent: usize,
    pub start_enabled: bool,
    pub start_time: String,
    pub stop_enabled: bool,
    pub stop_time: String,
}

impl Default for SchedulerSettings {
    fn default() -> Self {
        Self {
            max_concurrent: 4,
            start_enabled: false,
            start_time: "00:00".to_string(),
            stop_enabled: false,
            stop_time: "06:00".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub general: GeneralSettings,
    pub connection: ConnectionSettings,
    pub file_types: FileTypesSettings,
    pub save_to: SaveToSettings,
    pub downloads: DownloadsBehaviorSettings,
    pub proxy: ProxySettings,
    pub site_logins: Vec<SiteLogin>,
    pub sounds: SoundsSettings,
    pub scheduler: SchedulerSettings,
    pub custom_categories: Vec<String>,
    pub quota_history: Vec<(i64, u64)>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            general: GeneralSettings::default(),
            connection: ConnectionSettings::default(),
            file_types: FileTypesSettings::default(),
            save_to: SaveToSettings::default(),
            downloads: DownloadsBehaviorSettings::default(),
            proxy: ProxySettings::default(),
            site_logins: Vec::new(),
            sounds: SoundsSettings::default(),
            scheduler: SchedulerSettings::default(),
            custom_categories: Vec::new(),
            quota_history: Vec::new(),
        }
    }
}

impl AppSettings {
    pub fn all_categories(&self) -> Vec<String> {
        let mut list: Vec<String> = DEFAULT_CATEGORIES.iter().map(|s| (*s).to_string()).collect();
        for c in &self.custom_categories {
            if !list.iter().any(|existing| existing.eq_ignore_ascii_case(c)) {
                list.push(c.clone());
            }
        }
        list
    }

    pub fn dir_for_category(&self, category: &str) -> PathBuf {
        self.save_to
            .category_dirs
            .get(category)
            .cloned()
            .or_else(|| self.save_to.category_dirs.get("General").cloned())
            .unwrap_or_else(|| PathBuf::from("Downloads"))
    }

    pub fn max_connections_for_host(&self, host: Option<&str>) -> u32 {
        if let Some(h) = host {
            let h_low = h.to_ascii_lowercase();
            for ex in &self.connection.exceptions {
                let pat = ex.server.trim().to_ascii_lowercase();
                if !pat.is_empty() && (h_low == pat || h_low.ends_with(&format!(".{pat}")) || h_low.contains(&pat)) {
                    return ex.max_connections.clamp(1, 32);
                }
            }
        }
        self.connection.default_max_conn.clamp(1, 32)
    }

    pub fn quota_used_bytes(&self, now_ts: i64) -> u64 {
        let window_secs = (self.connection.limit_hours.max(1) as i64) * 3600;
        self.quota_history
            .iter()
            .filter(|(ts, _)| now_ts - *ts <= window_secs)
            .map(|(_, bytes)| *bytes)
            .sum()
    }

    pub fn record_quota_bytes(&mut self, now_ts: i64, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let max_keep = 48 * 3600;
        self.quota_history.retain(|(ts, _)| now_ts - *ts <= max_keep);
        if let Some((last_ts, last_b)) = self.quota_history.last_mut() {
            if now_ts - *last_ts < 5 {
                *last_b += bytes;
                return;
            }
        }
        self.quota_history.push((now_ts, bytes));
    }

    pub fn matches_capture_extension(&self, url_str: &str) -> bool {
        let Ok(parsed) = url::Url::parse(url_str) else {
            return false;
        };
        let path = parsed.path();
        let Some(filename) = path.rsplit('/').next() else {
            return false;
        };
        let Some(ext) = filename.rsplit('.').next() else {
            return false;
        };
        if ext.len() == filename.len() || ext.is_empty() || ext.len() > 8 {
            return false;
        }
        let ext_upper = ext.to_ascii_uppercase();
        self.file_types
            .capture_extensions
            .split_whitespace()
            .any(|pattern| {
                let pat = pattern.to_ascii_uppercase();
                if let Some(prefix) = pat.strip_suffix('*') {
                    ext_upper.starts_with(prefix)
                } else {
                    ext_upper == pat
                }
            })
    }
}

pub fn detect_category(filename: &str, settings: &AppSettings) -> String {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext.is_empty() {
        return "General".to_string();
    }

    for cat in ["Compressed", "Documents", "Music", "Programs", "Video"] {
        if let Some(exts) = settings.file_types.category_extensions.get(cat) {
            if exts.iter().any(|pattern| {
                if let Some(prefix) = pattern.strip_suffix('*') {
                    ext.starts_with(&prefix.to_ascii_lowercase())
                } else {
                    ext.eq_ignore_ascii_case(pattern)
                }
            }) {
                return cat.to_string();
            }
        }
    }
    "General".to_string()
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_size_3dec(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.3} GB", b / GB)
    } else if b >= MB {
        format!("{:.3} MB", b / MB)
    } else if b >= KB {
        format!("{:.3} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_rate(bps: f64) -> String {
    if bps <= 0.0 {
        return String::new();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    if bps >= GB {
        format!("{:.3} GB/sec", bps / GB)
    } else if bps >= MB {
        format!("{:.3} MB/sec", bps / MB)
    } else if bps >= KB {
        format!("{:.2} KB/sec", bps / KB)
    } else {
        format!("{:.0} B/sec", bps)
    }
}

pub fn format_eta(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h} hr {m} min")
    } else if m > 0 {
        format!("{m} min {s} sec")
    } else {
        format!("{s} sec")
    }
}

pub fn make_unique_path(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = path.extension().and_then(|e| e.to_str());

    for i in 1..10_000 {
        let candidate_name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({i}).{e}"),
            _ => format!("{stem} ({i})"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    path.to_path_buf()
}
