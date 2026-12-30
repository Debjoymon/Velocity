use crate::model::{
    AppSettings, DownloadItem, DownloadStatus, DuplicateAction, ProxyMode, SegmentProgress,
    make_unique_path,
};
use chrono::Local;
use futures_util::StreamExt;
use percent_encoding::percent_decode_str;
use reqwest::header::{
    HeaderMap, HeaderValue, ACCEPT_ENCODING, ACCEPT_RANGES, AUTHORIZATION, CONTENT_DISPOSITION,
    CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, COOKIE, RANGE, REFERER, USER_AGENT,
};
use reqwest::{Client, Proxy, StatusCode};
use std::collections::{HashMap, VecDeque};
use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use url::Url;
use uuid::Uuid;

const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const MIN_SPLIT_SIZE: u64 = 262_144; // 256 KB
const MIN_STEAL_REMAINING: u64 = 524_288; // 512 KB
const WORKER_WRITE_BUF_BYTES: usize = 256 * 1024; // 256 KB
const WORKER_FLUSH_INTERVAL_MS: u64 = 200;
const _: () = assert!(WORKER_WRITE_BUF_BYTES <= MIN_STEAL_REMAINING as usize);

#[derive(Debug, Clone, PartialEq, Eq)]
enum StreamExit {
    Completed,
    PausedOrCancelled,
    QuotaReached,
    StreamEnded,
    TransientErr(String),
}

fn flush_worker_buffer(
    file: &File,
    part_path: &std::path::Path,
    idx: usize,
    segs_shared: &Arc<Mutex<Vec<SegmentProgress>>>,
    session_bytes: &Arc<AtomicU64>,
    write_offset: &mut u64,
    buf: &mut Vec<u8>,
) -> Result<(u64, bool), String> {
    if buf.is_empty() {
        return Ok((0, false));
    }

    let seg_end = {
        let segs = segs_shared.lock().unwrap();
        segs[idx].end
    };
    if *write_offset > seg_end {
        buf.clear();
        let mut segs = segs_shared.lock().unwrap();
        if let Some(s) = segs.get_mut(idx) {
            s.info = "Completed".to_string();
        }
        return Ok((0, true));
    }

    let max_take = (seg_end - *write_offset + 1) as usize;
    let take = buf.len().min(max_take);
    write_at_offset(file, *write_offset, &buf[..take]).map_err(|e| {
        if e.raw_os_error() == Some(112) {
            format!("Not enough space on {}", drive_or_dir_label(part_path))
        } else {
            format!("Disk write error: {e}")
        }
    })?;

    let take_u64 = take as u64;
    *write_offset += take_u64;
    session_bytes.fetch_add(take_u64, Ordering::Relaxed);

    let done = {
        let mut segs = segs_shared.lock().unwrap();
        let s = &mut segs[idx];
        s.downloaded = (*write_offset - s.start).min(s.len());
        if *write_offset > s.end {
            s.info = "Completed".to_string();
            true
        } else {
            false
        }
    };
    buf.clear();
    Ok((take_u64, done))
}

#[derive(Debug, Clone)]
pub struct ExtraRequestHeaders {
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub auth_user: Option<String>,
    pub auth_pass: Option<String>,
}

impl Default for ExtraRequestHeaders {
    fn default() -> Self {
        Self {
            referer: None,
            user_agent: None,
            cookies: None,
            auth_user: None,
            auth_pass: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProbeResult {
    pub final_url: String,
    pub file_name: String,
    pub content_length: Option<u64>,
    pub resume_capable: bool,
    pub content_type: Option<String>,
    pub headers_preview: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlSignal {
    Run,
    Pause,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct LiveSnapshot {
    pub status: DownloadStatus,
    pub downloaded: u64,
    pub total_size: Option<u64>,
    pub resume_capable: bool,
    pub transfer_rate_bps: f64,
    pub eta_secs: Option<u64>,
    pub segments: Vec<SegmentProgress>,
    pub final_path: Option<PathBuf>,
    pub completed_now: bool,
    pub quota_delta_bytes: u64,
    pub reset_segments: bool,
}

struct ActiveTask {
    control_tx: watch::Sender<ControlSignal>,
    speed_limit_kbps: Arc<AtomicU64>,
    snapshot: Arc<Mutex<LiveSnapshot>>,
    finished: Arc<AtomicBool>,
}

#[derive(Clone)]
pub struct DownloadManager {
    runtime: tokio::runtime::Handle,
    tasks: Arc<Mutex<HashMap<Uuid, ActiveTask>>>,
    global_speed_limit_kbps: Arc<AtomicU64>,
    global_throttle: SharedThrottle,
}

impl DownloadManager {
    pub fn new(runtime: tokio::runtime::Handle) -> Self {
        let global_speed_limit_kbps = Arc::new(AtomicU64::new(0));
        let global_throttle = SharedThrottle::new(global_speed_limit_kbps.clone());
        Self {
            runtime,
            tasks: Arc::new(Mutex::new(HashMap::new())),
            global_speed_limit_kbps,
            global_throttle,
        }
    }

    pub fn set_global_speed_limit(&self, enabled: bool, max_kb_per_sec: u64) {
        let val = if enabled { max_kb_per_sec } else { 0 };
        self.global_speed_limit_kbps.store(val, Ordering::Relaxed);
    }

    pub fn is_running(&self, id: Uuid) -> bool {
        let map = self.tasks.lock().unwrap();
        if let Some(t) = map.get(&id) {
            !t.finished.load(Ordering::Relaxed)
        } else {
            false
        }
    }

    pub fn set_speed_limit(&self, id: Uuid, enabled: bool, max_kb_per_sec: u64) {
        let map = self.tasks.lock().unwrap();
        if let Some(t) = map.get(&id) {
            let val = if enabled { max_kb_per_sec } else { 0 };
            t.speed_limit_kbps.store(val, Ordering::Relaxed);
        }
    }

    pub fn pause(&self, id: Uuid) {
        let map = self.tasks.lock().unwrap();
        if let Some(t) = map.get(&id) {
            let _ = t.control_tx.send(ControlSignal::Pause);
        }
    }

    pub fn pause_all(&self) {
        let map = self.tasks.lock().unwrap();
        for t in map.values() {
            let _ = t.control_tx.send(ControlSignal::Pause);
        }
    }

    pub fn cancel(&self, id: Uuid) {
        let map = self.tasks.lock().unwrap();
        if let Some(t) = map.get(&id) {
            let _ = t.control_tx.send(ControlSignal::Cancel);
        }
    }

    pub fn poll_snapshots(&self) -> Vec<(Uuid, LiveSnapshot, bool)> {
        let mut out = Vec::new();
        let mut finished_ids = Vec::new();
        let mut map = self.tasks.lock().unwrap();
        for (id, task) in map.iter() {
            let is_fin = task.finished.load(Ordering::Relaxed);
            let mut snap = task.snapshot.lock().unwrap();
            let snapshot_clone = snap.clone();
            snap.completed_now = false;
            snap.quota_delta_bytes = 0;
            snap.reset_segments = false;
            drop(snap);
            out.push((*id, snapshot_clone, is_fin));
            if is_fin {
                finished_ids.push(*id);
            }
        }
        for id in finished_ids {
            map.remove(&id);
        }
        out
    }

    pub fn start_or_resume(&self, item: DownloadItem, settings: AppSettings) {
        if self.is_running(item.id) {
            return;
        }
        self.spawn_download_task(item, settings, None, false);
    }

    pub fn restart_or_resume(&self, item: DownloadItem, settings: AppSettings, reset_part: bool) {
        let prev_opt = {
            let mut map = self.tasks.lock().unwrap();
            map.remove(&item.id)
        };
        if let Some(ref prev) = prev_opt {
            let sig = if reset_part {
                ControlSignal::Cancel
            } else {
                ControlSignal::Pause
            };
            let _ = prev.control_tx.send(sig);
        }
        self.spawn_download_task(item, settings, prev_opt, reset_part);
    }

    fn spawn_download_task(
        &self,
        mut item: DownloadItem,
        settings: AppSettings,
        prev_opt: Option<ActiveTask>,
        reset_part: bool,
    ) {
        let (control_tx, control_rx) = watch::channel(ControlSignal::Run);
        let init_limit = if item.speed_limit.enabled {
            item.speed_limit.max_kb_per_sec
        } else {
            0
        };
        let speed_limit_kbps = Arc::new(AtomicU64::new(init_limit));
        let finished = Arc::new(AtomicBool::new(false));
        let snapshot = Arc::new(Mutex::new(LiveSnapshot {
            status: DownloadStatus::Connecting,
            downloaded: if reset_part { 0 } else { item.downloaded },
            total_size: item.total_size,
            resume_capable: item.resume_capable,
            transfer_rate_bps: 0.0,
            eta_secs: None,
            segments: if reset_part { Vec::new() } else { item.segments.clone() },
            final_path: None,
            completed_now: false,
            quota_delta_bytes: 0,
            reset_segments: reset_part,
        }));

        {
            let mut map = self.tasks.lock().unwrap();
            map.insert(
                item.id,
                ActiveTask {
                    control_tx,
                    speed_limit_kbps: speed_limit_kbps.clone(),
                    snapshot: snapshot.clone(),
                    finished: finished.clone(),
                },
            );
        }

        let global_throttle = self.global_throttle.clone();
        self.runtime.spawn(async move {
            if let Some(prev) = prev_opt {
                let deadline = Instant::now() + Duration::from_secs(5);
                while !prev.finished.load(Ordering::Acquire) && Instant::now() < deadline {
                    if *control_rx.borrow() != ControlSignal::Run {
                        let mut snap = snapshot.lock().unwrap();
                        snap.status = DownloadStatus::Paused;
                        snap.transfer_rate_bps = 0.0;
                        snap.eta_secs = None;
                        finished.store(true, Ordering::Release);
                        return;
                    }
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                if !reset_part {
                    let prev_snap = prev.snapshot.lock().unwrap();
                    if !prev_snap.segments.is_empty() && prev_snap.downloaded >= item.downloaded {
                        item.segments = prev_snap.segments.clone();
                        item.downloaded = prev_snap.downloaded;
                    }
                }
            }
            if reset_part {
                let _ = std::fs::remove_file(item.part_path());
                let _ = std::fs::remove_file(item.legacy_part_path());
                item.downloaded = 0;
                item.segments.clear();
            }

            let res = run_download_job(
                item,
                settings,
                control_rx,
                speed_limit_kbps,
                global_throttle,
                snapshot.clone(),
            )
            .await;

            if let Err(err) = res {
                let mut snap = snapshot.lock().unwrap();
                if matches!(snap.status, DownloadStatus::Downloading | DownloadStatus::Connecting) {
                    snap.status = DownloadStatus::Error(err);
                    snap.transfer_rate_bps = 0.0;
                    snap.eta_secs = None;
                }
            }
            finished.store(true, Ordering::Release);
        });
    }
}

pub fn build_client(settings: &AppSettings) -> Result<Client, String> {
    build_client_inner(settings, false)
}

pub fn build_download_client(settings: &AppSettings) -> Result<Client, String> {
    build_client_inner(settings, true)
}

fn build_client_inner(settings: &AppSettings, http1_only: bool) -> Result<Client, String> {
    let mut builder = Client::builder()
        .redirect(reqwest::redirect::Policy::limited(15))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(32)
        .tcp_nodelay(true);
    if http1_only {
        // Like IDM, give each parallel segment its own independent TCP connection
        builder = builder.http1_only();
    }

    let p = &settings.proxy;
    match p.mode {
        ProxyMode::None => {
            if p.enabled && !p.proxy_url.trim().is_empty() {
                let mut proxy = Proxy::all(p.proxy_url.trim())
                    .map_err(|e| format!("Invalid proxy URL: {e}"))?;
                if !p.username.is_empty() {
                    proxy = proxy.basic_auth(&p.username, &p.password);
                }
                builder = builder.proxy(proxy);
            }
        }
        ProxyMode::System => {
            let (sys_en, host, port, _pac) = crate::storage::read_windows_system_proxy();
            if sys_en && !host.is_empty() {
                let url_str = if port.is_empty() {
                    format!("http://{host}")
                } else {
                    format!("http://{host}:{port}")
                };
                if let Ok(proxy) = Proxy::all(&url_str) {
                    builder = builder.proxy(proxy);
                }
            }
        }
        ProxyMode::AutoScript => {
            if !p.pac_url.trim().is_empty() && p.pac_url.starts_with("http") {
                if let Ok(proxy) = Proxy::all(p.pac_url.trim()) {
                    builder = builder.proxy(proxy);
                }
            }
        }
        ProxyMode::Manual => {
            let mut chosen: Option<String> = None;
            if p.use_socks && !p.socks_host.trim().is_empty() {
                let scheme = if p.socks_v5 { "socks5" } else { "socks4" };
                let port = if p.socks_port.trim().is_empty() { "1080" } else { p.socks_port.trim() };
                chosen = Some(format!("{scheme}://{}:{port}", p.socks_host.trim()));
            } else if !p.host.trim().is_empty() && (p.use_http || p.use_https) {
                let h = p.host.trim();
                let url_str = if h.contains("://") {
                    h.to_string()
                } else if p.port.trim().is_empty() {
                    format!("http://{h}")
                } else {
                    format!("http://{h}:{}", p.port.trim())
                };
                chosen = Some(url_str);
            }
            if let Some(url_str) = chosen {
                let mut proxy = Proxy::all(&url_str)
                    .map_err(|e| format!("Invalid proxy URL: {e}"))?;
                if !p.username.is_empty() {
                    proxy = proxy.basic_auth(&p.username, &p.password);
                }
                if !p.no_proxy_for.trim().is_empty() {
                    let list = p.no_proxy_for.split_whitespace().collect::<Vec<_>>().join(",");
                    proxy = proxy.no_proxy(reqwest::NoProxy::from_string(&list));
                }
                builder = builder.proxy(proxy);
            }
        }
    }

    builder
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn build_headers(
    url_str: &str,
    settings: &AppSettings,
    extra: &ExtraRequestHeaders,
) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    let custom_ua = settings.downloads.manual_user_agent.trim();
    let ua = extra
        .user_agent
        .as_deref()
        .filter(|s| !s.is_empty())
        .or_else(|| if !custom_ua.is_empty() { Some(custom_ua) } else { None })
        .unwrap_or(DEFAULT_USER_AGENT);
    if let Ok(v) = HeaderValue::from_str(ua) {
        headers.insert(USER_AGENT, v);
    }
    if let Some(ref_val) = extra.referer.as_deref().filter(|s| !s.is_empty()) {
        if let Ok(v) = HeaderValue::from_str(ref_val) {
            headers.insert(REFERER, v);
        }
    }
    if let Some(cookie_val) = extra.cookies.as_deref().filter(|s| !s.is_empty()) {
        if let Ok(v) = HeaderValue::from_str(cookie_val) {
            headers.insert(COOKIE, v);
        }
    }

    // Auth header: explicit or from Site Logins
    let mut auth_pair: Option<(String, String)> = None;
    if let Some(user) = extra.auth_user.as_deref().filter(|s| !s.is_empty()) {
        auth_pair = Some((user.to_string(), extra.auth_pass.clone().unwrap_or_default()));
    } else if let Ok(parsed) = Url::parse(url_str) {
        if let Some(host) = parsed.host_str() {
            let h_low = host.to_ascii_lowercase();
            for login in &settings.site_logins {
                let pat = login.site.trim().to_ascii_lowercase();
                if !pat.is_empty() && (h_low == pat || h_low.ends_with(&format!(".{pat}")) || h_low.contains(&pat)) {
                    auth_pair = Some((login.username.clone(), login.password.clone()));
                    break;
                }
            }
        }
    }
    if let Some((u, p)) = auth_pair {
        use std::fmt::Write;
        let raw = format!("{u}:{p}");
        let mut enc = String::new();
        let _ = write!(&mut enc, "Basic {}", base64_encode(raw.as_bytes()));
        if let Ok(v) = HeaderValue::from_str(&enc) {
            headers.insert(AUTHORIZATION, v);
        }
    }

    headers
}

pub async fn probe_url(
    url_str: String,
    settings: AppSettings,
    extra: ExtraRequestHeaders,
) -> Result<ProbeResult, String> {
    let client = build_client(&settings)?;
    let headers = build_headers(&url_str, &settings, &extra);

    let mut final_url = url_str.clone();
    let mut content_length: Option<u64> = None;
    let mut resume_capable = false;
    let mut content_disposition: Option<String> = None;
    let mut content_type: Option<String> = None;
    let mut preview = Vec::new();

    if let Ok(resp) = client.head(&url_str).headers(headers.clone()).send().await {
        if resp.status().is_success() {
            final_url = resp.url().to_string();
            content_length = resp
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok());
            resume_capable = resp
                .headers()
                .get(ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_ascii_lowercase().contains("bytes"))
                .unwrap_or(false);
            content_disposition = resp
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            content_type = resp
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            for (k, v) in resp.headers().iter().take(12) {
                if let Ok(val) = v.to_str() {
                    preview.push((k.to_string(), val.to_string()));
                }
            }
        }
    }

    // Fallback to ranged GET bytes=0-0 if HEAD didn't give complete info
    if content_length.is_none() || !resume_capable || content_disposition.is_none() {
        let mut range_headers = headers;
        range_headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));
        let resp = client
            .get(&final_url)
            .headers(range_headers)
            .send()
            .await
            .map_err(|e| format!("Failed to reach URL: {e}"))?;

        final_url = resp.url().to_string();
        let status = resp.status();
        if status == StatusCode::PARTIAL_CONTENT {
            resume_capable = true;
            if let Some(cr) = resp
                .headers()
                .get(CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
            {
                if let Some(total) = parse_content_range_total(cr) {
                    content_length = Some(total);
                }
            }
        } else if status.is_success() {
            if content_length.is_none() {
                content_length = resp
                    .headers()
                    .get(CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<u64>().ok());
            }
            if !resume_capable {
                resume_capable = resp
                    .headers()
                    .get(ACCEPT_RANGES)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.to_ascii_lowercase().contains("bytes"))
                    .unwrap_or(false);
            }
        } else if content_length.is_none() {
            return Err(format!("Server returned HTTP {}", status.as_u16()));
        }

        if content_disposition.is_none() {
            content_disposition = resp
                .headers()
                .get(CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
        }
        if content_type.is_none() {
            content_type = resp
                .headers()
                .get(CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
        }
        if preview.is_empty() {
            for (k, v) in resp.headers().iter().take(12) {
                if let Ok(val) = v.to_str() {
                    preview.push((k.to_string(), val.to_string()));
                }
            }
        }
    }

    let file_name = extract_filename(content_disposition.as_deref(), &final_url);

    Ok(ProbeResult {
        final_url,
        file_name,
        content_length,
        resume_capable,
        content_type,
        headers_preview: preview,
    })
}

pub fn parse_content_range_total(header_val: &str) -> Option<u64> {
    let slash_part = header_val.split('/').nth(1)?.trim();
    if slash_part == "*" {
        return None;
    }
    slash_part.parse::<u64>().ok()
}

pub fn extract_filename(content_disposition: Option<&str>, url_str: &str) -> String {
    if let Some(cd) = content_disposition {
        if let Some(name) = parse_content_disposition(cd) {
            let cleaned = sanitize_filename(&name);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }

    if let Ok(parsed) = Url::parse(url_str) {
        if let Some(seg) = parsed.path_segments().and_then(|s| s.last()) {
            let decoded = percent_decode_str(seg).decode_utf8_lossy().to_string();
            let cleaned = sanitize_filename(&decoded);
            if !cleaned.is_empty() {
                return cleaned;
            }
        }
    }

    "download.bin".to_string()
}

pub fn parse_content_disposition(cd: &str) -> Option<String> {
    // Prefer RFC 5987 filename*=UTF-8''...
    for part in cd.split(';') {
        let trimmed = part.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("filename*=") {
            let val = trimmed["filename*=".len()..].trim().trim_matches('"');
            let encoded = if let Some(idx) = val.find("''") {
                &val[idx + 2..]
            } else {
                val
            };
            let decoded = percent_decode_str(encoded).decode_utf8_lossy().to_string();
            if !decoded.trim().is_empty() {
                return Some(decoded.trim().to_string());
            }
        }
    }
    for part in cd.split(';') {
        let trimmed = part.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("filename=") {
            let val = trimmed["filename=".len()..].trim().trim_matches('"');
            let decoded = percent_decode_str(val).decode_utf8_lossy().to_string();
            if !decoded.trim().is_empty() {
                return Some(decoded.trim().to_string());
            }
        }
    }
    None
}

pub fn sanitize_filename(name: &str) -> String {
    let stripped = name
        .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_")
        .trim()
        .trim_matches('.')
        .to_string();
    stripped
}

pub fn create_initial_segments(total_size: u64, num_conn: usize) -> Vec<SegmentProgress> {
    if total_size == 0 {
        return vec![];
    }
    let n = num_conn.max(1).min(total_size as usize);
    let base = total_size / n as u64;
    let rem = total_size % n as u64;
    let mut segs = Vec::with_capacity(n);
    let mut cursor = 0u64;
    for i in 0..n {
        let len = base + if (i as u64) < rem { 1 } else { 0 };
        let end = cursor + len - 1;
        segs.push(SegmentProgress {
            id: i + 1,
            start: cursor,
            end,
            downloaded: 0,
            info: "Connecting...".to_string(),
        });
        cursor = end + 1;
    }
    segs
}

/// Attempts dynamic work-stealing from the segment with the largest remaining byte range.
pub fn steal_segment(segments: &mut Vec<SegmentProgress>) -> Option<usize> {
    let mut best_idx: Option<usize> = None;
    let mut best_remaining: u64 = 0;

    for (idx, seg) in segments.iter().enumerate() {
        let total = seg.len();
        if seg.downloaded >= total {
            continue;
        }
        let rem = total - seg.downloaded;
        if rem >= MIN_STEAL_REMAINING * 2 && rem > best_remaining {
            best_remaining = rem;
            best_idx = Some(idx);
        }
    }

    let victim_idx = best_idx?;
    let victim = &mut segments[victim_idx];
    let current_pos = victim.start + victim.downloaded;
    let remaining = victim.end - current_pos + 1;
    let mid = current_pos + remaining / 2;
    let new_start = mid;
    let new_end = victim.end;
    victim.end = mid - 1;

    let new_id = segments.len() + 1;
    segments.push(SegmentProgress {
        id: new_id,
        start: new_start,
        end: new_end,
        downloaded: 0,
        info: "Connecting...".to_string(),
    });
    Some(segments.len() - 1)
}

pub fn compute_retry_delay_secs(attempt: u32, base_secs: u32) -> u64 {
    let base = base_secs.max(1) as u64;
    let shift = attempt.saturating_sub(1).min(5);
    base.saturating_mul(1u64 << shift).min(30)
}

pub fn is_retryable_status(status: StatusCode) -> bool {
    let code = status.as_u16();
    code == 408 || code == 429 || (500..=599).contains(&code)
}

pub fn validate_segment_response(
    status: StatusCode,
    req_start: u64,
    content_range: Option<&str>,
) -> Result<(), (bool, String)> {
    if status == StatusCode::PARTIAL_CONTENT {
        if let Some(cr) = content_range {
            let trimmed = cr.trim();
            if let Some(rest) = trimmed.strip_prefix("bytes ").or_else(|| trimmed.strip_prefix("BYTES ")) {
                if let Some((start_str, _)) = rest.split_once('-') {
                    if let Ok(actual_start) = start_str.trim().parse::<u64>() {
                        if actual_start != req_start {
                            return Err((
                                false,
                                format!("Server returned unexpected byte range: {trimmed}"),
                            ));
                        }
                    }
                }
            }
        }
        return Ok(());
    }
    if status.is_success() {
        if req_start == 0 {
            return Ok(());
        }
        return Err((
            false,
            format!("Server ignored Range header (HTTP {})", status.as_u16()),
        ));
    }
    Err((is_retryable_status(status), format!("HTTP {}", status.as_u16())))
}

pub fn build_ytdlp_proxy_url(settings: &AppSettings) -> Option<String> {
    use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};

    let p = &settings.proxy;
    match p.mode {
        ProxyMode::Manual => {
            let (scheme, host, port) = if p.use_socks && !p.socks_host.trim().is_empty() {
                let sch = if p.socks_v5 { "socks5" } else { "socks4" };
                let pt = if p.socks_port.trim().is_empty() {
                    "1080"
                } else {
                    p.socks_port.trim()
                };
                (sch, p.socks_host.trim(), pt)
            } else if !p.host.trim().is_empty() {
                let pt = if p.port.trim().is_empty() {
                    "8080"
                } else {
                    p.port.trim()
                };
                ("http", p.host.trim(), pt)
            } else {
                return None;
            };
            let h_clean = host
                .strip_prefix("http://")
                .or_else(|| host.strip_prefix("https://"))
                .or_else(|| host.strip_prefix("socks5://"))
                .or_else(|| host.strip_prefix("socks4://"))
                .unwrap_or(host);
            let auth = if !p.username.trim().is_empty() {
                let u = utf8_percent_encode(p.username.trim(), NON_ALPHANUMERIC).to_string();
                let pw = utf8_percent_encode(&p.password, NON_ALPHANUMERIC).to_string();
                format!("{u}:{pw}@")
            } else {
                String::new()
            };
            Some(format!("{scheme}://{auth}{h_clean}:{port}"))
        }
        ProxyMode::System => {
            let (sys_en, host, port, _pac) = crate::storage::read_windows_system_proxy();
            if sys_en && !host.trim().is_empty() {
                if port.trim().is_empty() {
                    Some(format!("http://{}", host.trim()))
                } else {
                    Some(format!("http://{}:{}", host.trim(), port.trim()))
                }
            } else {
                None
            }
        }
        ProxyMode::None | ProxyMode::AutoScript => None,
    }
}

async fn sleep_with_cancel(secs: u64, control_rx: &watch::Receiver<ControlSignal>) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if *control_rx.borrow() != ControlSignal::Run {
            return false;
        }
        let rem = end.saturating_duration_since(Instant::now());
        tokio::time::sleep(rem.min(Duration::from_millis(200))).await;
    }
    *control_rx.borrow() == ControlSignal::Run
}

#[derive(Clone)]
struct SharedThrottle {
    limit_kbps: Arc<AtomicU64>,
    state: Arc<Mutex<(Instant, u64)>>,
}

impl SharedThrottle {
    fn new(limit_kbps: Arc<AtomicU64>) -> Self {
        Self {
            limit_kbps,
            state: Arc::new(Mutex::new((Instant::now(), 0))),
        }
    }

    async fn consume(&self, bytes: u64) {
        let kb = self.limit_kbps.load(Ordering::Relaxed);
        if kb == 0 {
            return;
        }
        let bps = kb * 1024;
        let sleep_dur = {
            let mut guard = self.state.lock().unwrap();
            let now = Instant::now();
            if now.duration_since(guard.0) >= Duration::from_secs(1) {
                guard.0 = now;
                guard.1 = 0;
            }
            guard.1 += bytes;
            if guard.1 > bps {
                let over = guard.1 - bps;
                let secs = over as f64 / bps as f64;
                Some(Duration::from_secs_f64(secs.min(0.5)))
            } else {
                None
            }
        };
        if let Some(d) = sleep_dur {
            tokio::time::sleep(d).await;
        }
    }
}

fn drive_or_dir_label(path: &std::path::Path) -> String {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        format!("{}:\\", bytes[0].to_ascii_uppercase() as char)
    } else {
        path.parent()
            .map(|p| p.to_string_lossy().to_string())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| "disk".to_string())
    }
}

#[cfg(windows)]
fn set_file_sparse(file: &File, sparse: bool) -> bool {
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    struct FileSetSparseBuffer {
        set_sparse: u8,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn DeviceIoControl(
            h_device: isize,
            dw_io_control_code: u32,
            lp_in_buffer: *const core::ffi::c_void,
            n_in_buffer_size: u32,
            lp_out_buffer: *mut core::ffi::c_void,
            n_out_buffer_size: u32,
            lp_bytes_returned: *mut u32,
            lp_overlapped: *mut core::ffi::c_void,
        ) -> i32;
    }

    const FSCTL_SET_SPARSE: u32 = 0x0009_00C4;
    let buf = FileSetSparseBuffer {
        set_sparse: if sparse { 1 } else { 0 },
    };
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle() as isize,
            FSCTL_SET_SPARSE,
            &buf as *const FileSetSparseBuffer as *const core::ffi::c_void,
            std::mem::size_of::<FileSetSparseBuffer>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    ok != 0
}

#[cfg(not(windows))]
fn set_file_sparse(_file: &File, _sparse: bool) -> bool {
    false
}

#[cfg(windows)]
fn check_free_disk_space(part_path: &std::path::Path, required_bytes: u64) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available_to_caller: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    if required_bytes == 0 {
        return Ok(());
    }
    let dir = match part_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(p) => p,
        None => return Ok(()),
    };
    let wide: Vec<u16> = dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_avail = 0u64;
    let mut total_bytes = 0u64;
    let mut total_free = 0u64;
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            &mut total_bytes,
            &mut total_free,
        )
    };
    if ok != 0 && free_avail < required_bytes {
        let loc = drive_or_dir_label(part_path);
        return Err(format!(
            "Not enough space on {loc} (need {})",
            crate::model::format_size(required_bytes)
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
fn check_free_disk_space(_part_path: &std::path::Path, _required_bytes: u64) -> Result<(), String> {
    Ok(())
}

pub fn parse_retry_after_secs(val: Option<&str>) -> Option<u64> {
    let trimmed = val?.trim();
    let secs = trimmed.parse::<u64>().ok()?;
    Some(secs.clamp(2, 60))
}

fn try_retire_worker(live_workers: &AtomicUsize) -> bool {
    live_workers
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
            if cur > 1 { Some(cur - 1) } else { None }
        })
        .is_ok()
}

struct ReceivingGuard<'a>(&'a AtomicUsize);

impl<'a> ReceivingGuard<'a> {
    fn new(counter: &'a AtomicUsize) -> Self {
        counter.fetch_add(1, Ordering::Relaxed);
        Self(counter)
    }
}

impl<'a> Drop for ReceivingGuard<'a> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

enum SegmentOutcome {
    Done,
    RateLimited,
}

#[cfg(windows)]
fn write_at_offset(file: &File, offset: u64, mut data: &[u8]) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    let mut pos = offset;
    while !data.is_empty() {
        let written = file.seek_write(data, pos)?;
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "failed to write bytes",
            ));
        }
        pos += written as u64;
        data = &data[written..];
    }
    Ok(())
}

#[cfg(unix)]
fn write_at_offset(file: &File, offset: u64, mut data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    let mut pos = offset;
    while !data.is_empty() {
        let written = file.write_at(data, pos)?;
        if written == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "failed to write bytes",
            ));
        }
        pos += written as u64;
        data = &data[written..];
    }
    Ok(())
}

async fn run_download_job(
    item: DownloadItem,
    settings: AppSettings,
    control_rx: watch::Receiver<ControlSignal>,
    speed_limit_kbps: Arc<AtomicU64>,
    global_throttle: SharedThrottle,
    snapshot: Arc<Mutex<LiveSnapshot>>,
) -> Result<(), String> {
    let low_url = item.url.to_ascii_lowercase();
    let is_stream = item.yt_watch_url.is_some()
        || low_url.contains(".m3u8")
        || low_url.contains(".mpd");
    if is_stream {
        let client = build_client(&settings)?;
        return run_ytdlp_download_job(
            item,
            settings,
            client,
            control_rx,
            global_throttle,
            snapshot,
        )
        .await;
    }
    let client = build_download_client(&settings)?;

    let extra = ExtraRequestHeaders {
        referer: item.referer.clone(),
        user_agent: item.user_agent.clone(),
        cookies: item.cookies.clone(),
        auth_user: item.auth_user.clone(),
        auth_pass: item.auth_pass.clone(),
    };
    let headers = build_headers(&item.url, &settings, &extra);

    // Ensure metadata is fresh if total_size is unknown or resuming
    let mut target_url = item.final_url.clone().unwrap_or_else(|| item.url.clone());
    let mut total_size = item.total_size;
    let mut resume_capable = item.resume_capable;

    if total_size.is_none() || item.segments.is_empty() {
        if let Ok(probe) = probe_url(target_url.clone(), settings.clone(), extra.clone()).await {
            target_url = probe.final_url;
            if total_size.is_none() {
                total_size = probe.content_length;
            }
            resume_capable = probe.resume_capable;
        }
    }

    if let Some(parent) = item.save_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create folder: {e}"))?;
    }

    let part_path = item.part_path();
    let host = Url::parse(&target_url)
        .ok()
        .and_then(|u| u.host_str().map(|s| s.to_string()));
    let max_conn = settings.max_connections_for_host(host.as_deref()) as usize;

    let use_parallel = resume_capable
        && matches!(total_size, Some(sz) if sz >= MIN_SPLIT_SIZE)
        && max_conn > 1;

    // Prepare quota & auto-retry settings
    let quota_enabled = settings.connection.download_limits_enabled;
    let quota_limit_bytes = settings.connection.limit_mb.saturating_mul(1024 * 1024);
    let initial_quota_used = settings.quota_used_bytes(Local::now().timestamp());
    let session_bytes = Arc::new(AtomicU64::new(0));
    let throttle = SharedThrottle::new(speed_limit_kbps);
    let max_retries = if settings.connection.auto_retry_enabled {
        settings.connection.auto_retry_max_attempts.max(1)
    } else {
        0
    };
    let retry_base = settings.connection.auto_retry_base_delay_secs.max(1);

    if !use_parallel {
        // Single-connection streaming download with auto-retry & Range resume on reconnect
        let existing_part_len = if resume_capable && part_path.exists() {
            std::fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        let mut downloaded: u64 = match total_size {
            Some(sz) if existing_part_len > 0 && existing_part_len <= sz => existing_part_len,
            None if existing_part_len > 0 => existing_part_len,
            _ => 0,
        };
        if let Some(sz) = total_size {
            check_free_disk_space(&part_path, sz.saturating_sub(downloaded))?;
        }

        {
            let mut snap = snapshot.lock().unwrap();
            snap.status = DownloadStatus::Downloading;
            snap.downloaded = downloaded;
            snap.total_size = total_size;
            snap.resume_capable = resume_capable;
            snap.segments = vec![SegmentProgress {
                id: 1,
                start: 0,
                end: total_size.map(|s| s.saturating_sub(1)).unwrap_or(0),
                downloaded,
                info: "Connecting...".to_string(),
            }];
        }

        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .open(&part_path)
            .map_err(|e| format!("Cannot open file: {e}"))?;
        let file = Arc::new(file);

        let mut samples: VecDeque<(Instant, u64)> = VecDeque::new();
        samples.push_back((Instant::now(), downloaded));
        let mut smoothed_rate = 0.0f64;
        let mut last_tick = Instant::now();
        let mut last_quota_flush: u64 = 0;
        let mut attempt: u32 = 0;

        let already_complete = matches!(total_size, Some(sz) if sz > 0 && downloaded == sz);

        if !already_complete {
            'retry: loop {
                let sig = *control_rx.borrow();
                if sig == ControlSignal::Pause {
                    let _ = file.sync_data();
                    let mut snap = snapshot.lock().unwrap();
                    snap.status = DownloadStatus::Paused;
                    snap.downloaded = downloaded;
                    snap.transfer_rate_bps = 0.0;
                    snap.eta_secs = None;
                    if let Some(seg) = snap.segments.first_mut() {
                        seg.downloaded = downloaded;
                        seg.info = "Paused".to_string();
                    }
                    return Ok(());
                }
                if sig == ControlSignal::Cancel {
                    drop(file);
                    let _ = std::fs::remove_file(&part_path);
                    let mut snap = snapshot.lock().unwrap();
                    snap.status = DownloadStatus::Paused;
                    snap.downloaded = 0;
                    snap.segments.clear();
                    snap.reset_segments = true;
                    snap.transfer_rate_bps = 0.0;
                    snap.eta_secs = None;
                    return Ok(());
                }

                if downloaded == 0 {
                    let _ = file.set_len(0);
                }

                let mut req_headers = headers.clone();
                if downloaded > 0 && resume_capable {
                    let range_val = format!("bytes={downloaded}-");
                    if let Ok(v) = HeaderValue::from_str(&range_val) {
                        req_headers.insert(RANGE, v);
                    }
                }

                let resp = match client.get(&target_url).headers(req_headers).send().await {
                    Ok(r) => r,
                    Err(e) => {
                        attempt += 1;
                        if attempt > max_retries {
                            return Err(format!("Connection failed: {e}"));
                        }
                        let delay = compute_retry_delay_secs(attempt, retry_base);
                        {
                            let mut snap = snapshot.lock().unwrap();
                            snap.transfer_rate_bps = 0.0;
                            snap.eta_secs = None;
                            if let Some(seg) = snap.segments.first_mut() {
                                seg.info = format!("Network lost — retrying in {delay}s ({attempt}/{max_retries})...");
                            }
                        }
                        if !sleep_with_cancel(delay, &control_rx).await {
                            continue 'retry;
                        }
                        continue 'retry;
                    }
                };

                let status = resp.status();
                let retry_after = parse_retry_after_secs(
                    resp.headers()
                        .get("retry-after")
                        .and_then(|v| v.to_str().ok()),
                );
                if status != StatusCode::PARTIAL_CONTENT && !status.is_success() {
                    if !is_retryable_status(status) {
                        return Err(format!("HTTP {}", status.as_u16()));
                    }
                    attempt += 1;
                    if attempt > max_retries {
                        return Err(format!("HTTP {}", status.as_u16()));
                    }
                    let delay = retry_after
                        .unwrap_or_else(|| compute_retry_delay_secs(attempt, retry_base));
                    {
                        let mut snap = snapshot.lock().unwrap();
                        snap.transfer_rate_bps = 0.0;
                        snap.eta_secs = None;
                        if let Some(seg) = snap.segments.first_mut() {
                            seg.info = format!("Network lost — retrying in {delay}s ({attempt}/{max_retries})...");
                        }
                    }
                    if !sleep_with_cancel(delay, &control_rx).await {
                        continue 'retry;
                    }
                    continue 'retry;
                }

                if downloaded > 0 && status == StatusCode::OK {
                    downloaded = 0;
                    let _ = file.set_len(0);
                    samples.clear();
                    samples.push_back((Instant::now(), 0));
                }

                if total_size.is_none() {
                    total_size = resp.content_length().map(|cl| downloaded + cl);
                    if let Some(sz) = total_size {
                        check_free_disk_space(&part_path, sz.saturating_sub(downloaded))?;
                    }
                    let mut snap = snapshot.lock().unwrap();
                    snap.total_size = total_size;
                    if let (Some(sz), Some(seg)) = (total_size, snap.segments.first_mut()) {
                        seg.end = sz.saturating_sub(1);
                    }
                }
                {
                    let mut snap = snapshot.lock().unwrap();
                    if let Some(seg) = snap.segments.first_mut() {
                        seg.info = "Receiving data...".to_string();
                    }
                }

                let mut stream = resp.bytes_stream();
                let mut stream_err: Option<String> = None;

                loop {
                    let sig = *control_rx.borrow();
                    if sig == ControlSignal::Pause {
                        let _ = file.sync_data();
                        let mut snap = snapshot.lock().unwrap();
                        snap.status = DownloadStatus::Paused;
                        snap.downloaded = downloaded;
                        snap.transfer_rate_bps = 0.0;
                        snap.eta_secs = None;
                        if let Some(seg) = snap.segments.first_mut() {
                            seg.downloaded = downloaded;
                            seg.info = "Paused".to_string();
                        }
                        return Ok(());
                    }
                    if sig == ControlSignal::Cancel {
                        drop(file);
                        let _ = std::fs::remove_file(&part_path);
                        let mut snap = snapshot.lock().unwrap();
                        snap.status = DownloadStatus::Paused;
                        snap.transfer_rate_bps = 0.0;
                        return Ok(());
                    }

                    if quota_enabled
                        && initial_quota_used + session_bytes.load(Ordering::Relaxed) >= quota_limit_bytes
                    {
                        let _ = file.sync_data();
                        let mut snap = snapshot.lock().unwrap();
                        snap.status = DownloadStatus::Paused;
                        snap.downloaded = downloaded;
                        snap.transfer_rate_bps = 0.0;
                        if let Some(seg) = snap.segments.first_mut() {
                            seg.downloaded = downloaded;
                            seg.info = "Download limit reached".to_string();
                        }
                        return Ok(());
                    }

                    match tokio::time::timeout(Duration::from_secs(30), stream.next()).await {
                        Ok(Some(Ok(chunk))) => {
                            let len = chunk.len() as u64;
                            if len > 0 {
                                attempt = 0;
                            }
                            tokio::task::block_in_place(|| write_at_offset(&file, downloaded, &chunk))
                                .map_err(|e| {
                                    if e.raw_os_error() == Some(112) {
                                        format!("Not enough space on {}", drive_or_dir_label(&part_path))
                                    } else {
                                        format!("Disk write error: {e}")
                                    }
                                })?;
                            downloaded += len;
                            session_bytes.fetch_add(len, Ordering::Relaxed);
                            throttle.consume(len).await;
                            global_throttle.consume(len).await;

                            let now = Instant::now();
                            if now.duration_since(last_tick) >= Duration::from_millis(100) {
                                samples.push_back((now, downloaded));
                                while let Some((t, _)) = samples.front() {
                                    if now.duration_since(*t) > Duration::from_secs(2) {
                                        samples.pop_front();
                                    } else {
                                        break;
                                    }
                                }
                                let raw_rate = compute_rate(&samples);
                                smoothed_rate = smooth_rate_ema(smoothed_rate, raw_rate);
                                let eta = total_size.and_then(|sz| {
                                    if smoothed_rate > 1.0 && sz > downloaded {
                                        Some(((sz - downloaded) as f64 / smoothed_rate) as u64)
                                    } else {
                                        None
                                    }
                                });
                                let total_sess = session_bytes.load(Ordering::Relaxed);
                                let q_delta = total_sess.saturating_sub(last_quota_flush);
                                last_quota_flush = total_sess;

                                let mut snap = snapshot.lock().unwrap();
                                snap.downloaded = downloaded;
                                snap.transfer_rate_bps = smoothed_rate;
                                snap.eta_secs = eta;
                                snap.quota_delta_bytes += q_delta;
                                if let Some(seg) = snap.segments.first_mut() {
                                    seg.downloaded = downloaded;
                                    seg.info = "Receiving data...".to_string();
                                }
                                last_tick = now;
                            }
                        }
                        Ok(Some(Err(e))) => {
                            stream_err = Some(format!("Stream error: {e}"));
                            break;
                        }
                        Ok(None) => break,
                        Err(_) => {
                            stream_err = Some("Read timed out".to_string());
                            break;
                        }
                    }
                }

                if let Some(err_msg) = stream_err {
                    attempt += 1;
                    if attempt > max_retries {
                        return Err(err_msg);
                    }
                    let delay = compute_retry_delay_secs(attempt, retry_base);
                    {
                        let mut snap = snapshot.lock().unwrap();
                        snap.transfer_rate_bps = 0.0;
                        snap.eta_secs = None;
                        if let Some(seg) = snap.segments.first_mut() {
                            seg.info = format!("Network lost — retrying in {delay}s ({attempt}/{max_retries})...");
                        }
                    }
                    if !sleep_with_cancel(delay, &control_rx).await {
                        continue 'retry;
                    }
                    continue 'retry;
                }

                if let Some(sz) = total_size {
                    if downloaded < sz {
                        attempt += 1;
                        if attempt > max_retries {
                            return Err("Connection closed early".to_string());
                        }
                        let delay = compute_retry_delay_secs(attempt, retry_base);
                        {
                            let mut snap = snapshot.lock().unwrap();
                            snap.transfer_rate_bps = 0.0;
                            snap.eta_secs = None;
                            if let Some(seg) = snap.segments.first_mut() {
                                seg.info = format!("Network lost — retrying in {delay}s ({attempt}/{max_retries})...");
                            }
                        }
                        if !sleep_with_cancel(delay, &control_rx).await {
                            continue 'retry;
                        }
                        continue 'retry;
                    }
                }

                break 'retry;
            }
        }

        let _ = file.sync_data();
        drop(file);

        let final_path = finalize_part_file(&part_path, &item.save_path, settings.downloads.duplicate_action)?;
        let total_sess = session_bytes.load(Ordering::Relaxed);
        let q_delta = total_sess.saturating_sub(last_quota_flush);
        let mut snap = snapshot.lock().unwrap();
        snap.downloaded = downloaded;
        snap.total_size = Some(downloaded);
        snap.status = DownloadStatus::Complete;
        snap.transfer_rate_bps = 0.0;
        snap.eta_secs = None;
        snap.final_path = Some(final_path);
        snap.completed_now = true;
        snap.quota_delta_bytes += q_delta;
        if let Some(seg) = snap.segments.first_mut() {
            seg.downloaded = downloaded;
            seg.info = "Completed".to_string();
        }
        return Ok(());
    }

    // Multi-connection segmented parallel download with dynamic work-stealing
    let total = total_size.unwrap();
    let initial_segments = if !item.segments.is_empty() && part_path.exists() {
        let mut segs = item.segments.clone();
        for seg in &mut segs {
            if !seg.is_complete() {
                seg.info = "Connecting...".to_string();
            }
        }
        segs
    } else {
        create_initial_segments(total, max_conn)
    };

    let already_downloaded: u64 = initial_segments.iter().map(|s| s.downloaded).sum();
    let needed_bytes = total.saturating_sub(already_downloaded);
    check_free_disk_space(&part_path, needed_bytes)?;

    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(&part_path)
        .map_err(|e| format!("Cannot open part file: {e}"))?;
    set_file_sparse(&file, true);
    file.set_len(total)
        .map_err(|e| format_preallocate_error(&part_path, total, &e))?;
    let file = Arc::new(file);

    let segs_shared = Arc::new(Mutex::new(initial_segments.clone()));
    let error_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let worker_count = max_conn.min(initial_segments.len()).max(1);
    let live_workers = Arc::new(AtomicUsize::new(worker_count));
    let active_receiving = Arc::new(AtomicUsize::new(0));
    let max_allowed_workers = Arc::new(AtomicUsize::new(worker_count));

    {
        let mut snap = snapshot.lock().unwrap();
        snap.status = DownloadStatus::Downloading;
        snap.total_size = Some(total);
        snap.resume_capable = true;
        snap.segments = initial_segments;
    }

    // Determine initial unassigned segment indices
    let assigned = Arc::new(Mutex::new(Vec::<bool>::new()));
    {
        let s = segs_shared.lock().unwrap();
        let mut a = assigned.lock().unwrap();
        a.resize(s.len(), false);
    }

    let mut handles = Vec::new();
    for worker_id in 0..worker_count {
        let client_c = client.clone();
        let url_c = target_url.clone();
        let headers_c = headers.clone();
        let file_c = file.clone();
        let part_path_c = part_path.clone();
        let segs_c = segs_shared.clone();
        let assigned_c = assigned.clone();
        let ctrl_c = control_rx.clone();
        let err_c = error_slot.clone();
        let throttle_c = throttle.clone();
        let global_throttle_c = global_throttle.clone();
        let sess_c = session_bytes.clone();
        let live_c = live_workers.clone();
        let recv_c = active_receiving.clone();
        let cap_c = max_allowed_workers.clone();

        let h = tokio::spawn(async move {
            let mut already_retired = false;

            // Stagger ramp-up: first 4 workers at 60ms gaps, remaining at 200ms gaps (capped at 3s)
            if worker_id > 0 {
                let delay_ms = worker_ramp_delay_ms(worker_id);
                let deadline = Instant::now() + Duration::from_millis(delay_ms);
                while Instant::now() < deadline {
                    if *ctrl_c.borrow() != ControlSignal::Run || err_c.lock().unwrap().is_some() {
                        if !already_retired {
                            live_c.fetch_sub(1, Ordering::AcqRel);
                        }
                        return;
                    }
                    if worker_id >= cap_c.load(Ordering::Relaxed) {
                        let retired = {
                            let _segs = segs_c.lock().unwrap();
                            let _asg = assigned_c.lock().unwrap();
                            try_retire_worker(&live_c)
                        };
                        if retired {
                            return;
                        }
                    }
                    let rem = deadline.saturating_duration_since(Instant::now());
                    tokio::time::sleep(rem.min(Duration::from_millis(50))).await;
                }
            }

            loop {
                if *ctrl_c.borrow() != ControlSignal::Run {
                    break;
                }
                if err_c.lock().unwrap().is_some() {
                    break;
                }
                if quota_enabled && initial_quota_used + sess_c.load(Ordering::Relaxed) >= quota_limit_bytes {
                    break;
                }
                if live_c.load(Ordering::Relaxed) > cap_c.load(Ordering::Relaxed) {
                    let retired = {
                        let _segs = segs_c.lock().unwrap();
                        let _asg = assigned_c.lock().unwrap();
                        if live_c.load(Ordering::Relaxed) > cap_c.load(Ordering::Relaxed) {
                            try_retire_worker(&live_c)
                        } else {
                            false
                        }
                    };
                    if retired {
                        already_retired = true;
                        break;
                    }
                }

                // Pick next unassigned incomplete segment, or dynamically steal half of the biggest active one
                let seg_idx = {
                    let mut segs = segs_c.lock().unwrap();
                    let mut asg = assigned_c.lock().unwrap();
                    if asg.len() < segs.len() {
                        asg.resize(segs.len(), false);
                    }
                    let mut pick = None;
                    for i in 0..segs.len() {
                        if !asg[i] && !segs[i].is_complete() {
                            asg[i] = true;
                            pick = Some(i);
                            break;
                        }
                    }
                    if pick.is_none() {
                        if let Some(stolen_idx) = steal_segment(&mut segs) {
                            asg.resize(segs.len(), false);
                            asg[stolen_idx] = true;
                            pick = Some(stolen_idx);
                        }
                    }
                    if pick.is_none() {
                        live_c.fetch_sub(1, Ordering::AcqRel);
                        already_retired = true;
                    }
                    pick
                };

                let Some(idx) = seg_idx else {
                    break;
                };

                let res = download_segment(
                    worker_id,
                    idx,
                    &client_c,
                    &url_c,
                    &headers_c,
                    &file_c,
                    &part_path_c,
                    &segs_c,
                    &assigned_c,
                    &ctrl_c,
                    &throttle_c,
                    &global_throttle_c,
                    &sess_c,
                    &live_c,
                    &recv_c,
                    &cap_c,
                    quota_enabled,
                    quota_limit_bytes,
                    initial_quota_used,
                    max_retries,
                    retry_base,
                )
                .await;

                match res {
                    Ok(SegmentOutcome::Done) => {}
                    Ok(SegmentOutcome::RateLimited) => {
                        // Segment was already returned to assigned[idx] = false atomically inside download_segment
                        already_retired = true;
                        break;
                    }
                    Err(e) => {
                        let mut segs = segs_c.lock().unwrap();
                        if let Some(s) = segs.get_mut(idx) {
                            s.info = format!("Error: {e}");
                        }
                        let mut err_guard = err_c.lock().unwrap();
                        if err_guard.is_none() {
                            *err_guard = Some(e);
                        }
                        break;
                    }
                }
            }
            if !already_retired {
                live_c.fetch_sub(1, Ordering::AcqRel);
            }
        });
        handles.push(h);
    }

    // Telemetry loop ticks every 100ms
    let mut samples: VecDeque<(Instant, u64)> = VecDeque::new();
    let mut smoothed_rate = 0.0f64;
    let mut last_quota_flush: u64 = 0;

    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let now = Instant::now();
        let segs_copy = segs_shared.lock().unwrap().clone();
        let dl: u64 = segs_copy.iter().map(|s| s.downloaded).sum();

        samples.push_back((now, dl));
        while let Some((t, _)) = samples.front() {
            if now.duration_since(*t) > Duration::from_secs(2) {
                samples.pop_front();
            } else {
                break;
            }
        }
        let raw_rate = compute_rate(&samples);
        smoothed_rate = smooth_rate_ema(smoothed_rate, raw_rate);
        let eta = if smoothed_rate > 1.0 && total > dl {
            Some(((total - dl) as f64 / smoothed_rate) as u64)
        } else {
            None
        };

        let total_sess = session_bytes.load(Ordering::Relaxed);
        let q_delta = total_sess.saturating_sub(last_quota_flush);
        last_quota_flush = total_sess;

        {
            let mut snap = snapshot.lock().unwrap();
            snap.downloaded = dl;
            snap.transfer_rate_bps = smoothed_rate;
            snap.eta_secs = eta;
            snap.segments = segs_copy;
            snap.quota_delta_bytes += q_delta;
        }

        if handles.iter().all(|h| h.is_finished()) {
            break;
        }
    }

    for h in handles {
        let _ = h.await;
    }

    let final_segs = segs_shared.lock().unwrap().clone();
    let final_dl: u64 = final_segs.iter().map(|s| s.downloaded).sum();
    let sig = *control_rx.borrow();
    let err_opt = error_slot.lock().unwrap().clone();

    if sig == ControlSignal::Cancel {
        drop(file);
        let _ = std::fs::remove_file(&part_path);
        let mut snap = snapshot.lock().unwrap();
        snap.status = DownloadStatus::Paused;
        snap.downloaded = 0;
        snap.segments.clear();
        snap.reset_segments = true;
        snap.transfer_rate_bps = 0.0;
        snap.eta_secs = None;
        return Ok(());
    }

    if sig == ControlSignal::Pause {
        let _ = file.sync_data();
        let mut snap = snapshot.lock().unwrap();
        snap.status = DownloadStatus::Paused;
        snap.downloaded = final_dl;
        snap.transfer_rate_bps = 0.0;
        snap.eta_secs = None;
        snap.segments = final_segs
            .into_iter()
            .map(|mut s| {
                if !s.is_complete() {
                    s.info = "Paused".to_string();
                }
                s
            })
            .collect();
        return Ok(());
    }

    if quota_enabled
        && initial_quota_used + session_bytes.load(Ordering::Relaxed) >= quota_limit_bytes
        && !final_segs.iter().all(|s| s.is_complete())
    {
        let _ = file.sync_data();
        let mut snap = snapshot.lock().unwrap();
        snap.status = DownloadStatus::Paused;
        snap.downloaded = final_dl;
        snap.transfer_rate_bps = 0.0;
        snap.eta_secs = None;
        snap.segments = final_segs;
        return Ok(());
    }

    if let Some(err) = err_opt {
        let _ = file.sync_data();
        let mut snap = snapshot.lock().unwrap();
        snap.status = DownloadStatus::Error(err);
        snap.downloaded = final_dl;
        snap.transfer_rate_bps = 0.0;
        snap.eta_secs = None;
        snap.segments = final_segs;
        return Ok(());
    }

    if final_segs.iter().all(|s| s.is_complete()) {
        set_file_sparse(&file, false);
        let _ = file.sync_data();
        drop(file);
        let final_path =
            finalize_part_file(&part_path, &item.save_path, settings.downloads.duplicate_action)?;
        let mut snap = snapshot.lock().unwrap();
        snap.downloaded = final_dl;
        snap.status = DownloadStatus::Complete;
        snap.transfer_rate_bps = 0.0;
        snap.eta_secs = None;
        snap.segments = final_segs
            .into_iter()
            .map(|mut s| {
                s.info = "Completed".to_string();
                s
            })
            .collect();
        snap.final_path = Some(final_path);
        snap.completed_now = true;
    } else {
        let _ = file.sync_data();
        let mut snap = snapshot.lock().unwrap();
        snap.status = DownloadStatus::Error("Download ended incomplete — click Resume to continue".to_string());
        snap.downloaded = final_dl;
        snap.transfer_rate_bps = 0.0;
        snap.eta_secs = None;
        snap.segments = final_segs;
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn download_segment(
    worker_id: usize,
    idx: usize,
    client: &Client,
    url_str: &str,
    base_headers: &HeaderMap,
    file: &Arc<File>,
    part_path: &std::path::Path,
    segs_shared: &Arc<Mutex<Vec<SegmentProgress>>>,
    assigned: &Arc<Mutex<Vec<bool>>>,
    control_rx: &watch::Receiver<ControlSignal>,
    throttle: &SharedThrottle,
    global_throttle: &SharedThrottle,
    session_bytes: &Arc<AtomicU64>,
    live_workers: &Arc<AtomicUsize>,
    active_receiving: &Arc<AtomicUsize>,
    max_allowed_workers: &Arc<AtomicUsize>,
    quota_enabled: bool,
    quota_limit_bytes: u64,
    initial_quota_used: u64,
    max_retries: u32,
    retry_base: u32,
) -> Result<SegmentOutcome, String> {
    let mut attempt = 0u32;

    loop {
        if *control_rx.borrow() != ControlSignal::Run {
            return Ok(SegmentOutcome::Done);
        }
        if quota_enabled
            && initial_quota_used + session_bytes.load(Ordering::Relaxed) >= quota_limit_bytes
        {
            let mut segs = segs_shared.lock().unwrap();
            if let Some(s) = segs.get_mut(idx) {
                s.info = "Download limit reached".to_string();
            }
            return Ok(SegmentOutcome::Done);
        }

        let (req_start, req_end) = {
            let mut segs = segs_shared.lock().unwrap();
            let seg = &mut segs[idx];
            let pos = seg.start + seg.downloaded;
            if pos > seg.end {
                seg.info = "Completed".to_string();
                return Ok(SegmentOutcome::Done);
            }
            seg.info = if attempt == 0 {
                "Connecting...".to_string()
            } else {
                format!("Retrying ({attempt})...")
            };
            (pos, seg.end)
        };

        let mut hdrs = base_headers.clone();
        let range_val = format!("bytes={req_start}-{req_end}");
        if let Ok(v) = HeaderValue::from_str(&range_val) {
            hdrs.insert(RANGE, v);
        }

        let resp = match client.get(url_str).headers(hdrs).send().await {
            Ok(r) => r,
            Err(e) => {
                attempt += 1;
                if attempt > max_retries {
                    return Err(format!("Network error: {e}"));
                }
                let delay = compute_retry_delay_secs(attempt, retry_base);
                {
                    let mut segs = segs_shared.lock().unwrap();
                    if let Some(s) = segs.get_mut(idx) {
                        s.info = format!("Network lost — retrying in {delay}s ({attempt}/{max_retries})...");
                    }
                }
                if !sleep_with_cancel(delay, control_rx).await {
                    return Ok(SegmentOutcome::Done);
                }
                continue;
            }
        };

        let status = resp.status();
        let retry_after = parse_retry_after_secs(
            resp.headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok()),
        );
        if status == StatusCode::TOO_MANY_REQUESTS || status == StatusCode::SERVICE_UNAVAILABLE {
            let receiving = active_receiving.load(Ordering::Relaxed);
            if receiving > 0 || worker_id > 0 {
                max_allowed_workers.fetch_min(receiving.max(1), Ordering::Relaxed);
                let retired = {
                    let mut segs = segs_shared.lock().unwrap();
                    let mut asg = assigned.lock().unwrap();
                    if try_retire_worker(live_workers) {
                        if idx < asg.len() {
                            asg[idx] = false;
                        }
                        if let Some(s) = segs.get_mut(idx) {
                            if !s.is_complete() {
                                s.info = "Queued (server limit)".to_string();
                            }
                        }
                        true
                    } else {
                        false
                    }
                };
                if retired {
                    return Ok(SegmentOutcome::RateLimited);
                }
            }
        }

        let content_range = resp
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|v| v.to_str().ok());
        if let Err((retryable, msg)) = validate_segment_response(status, req_start, content_range) {
            if !retryable {
                return Err(msg);
            }
            attempt += 1;
            if attempt > max_retries {
                return Err(msg);
            }
            let delay = retry_after.unwrap_or_else(|| compute_retry_delay_secs(attempt, retry_base));
            {
                let mut segs = segs_shared.lock().unwrap();
                if let Some(s) = segs.get_mut(idx) {
                    s.info = format!("Server busy ({}) — retrying in {delay}s ({attempt}/{max_retries})...", status.as_u16());
                }
            }
            if !sleep_with_cancel(delay, control_rx).await {
                return Ok(SegmentOutcome::Done);
            }
            continue;
        }

        let _receiving_guard = ReceivingGuard::new(active_receiving);
        {
            let mut segs = segs_shared.lock().unwrap();
            if let Some(s) = segs.get_mut(idx) {
                s.info = "Receiving data...".to_string();
            }
        }

        let mut stream = resp.bytes_stream();
        let mut cursor = req_start;
        let mut write_buf: Vec<u8> = Vec::with_capacity(WORKER_WRITE_BUF_BYTES);
        let mut last_flush = Instant::now();
        let mut exit = StreamExit::StreamEnded;

        loop {
            if *control_rx.borrow() != ControlSignal::Run {
                exit = StreamExit::PausedOrCancelled;
                break;
            }
            if quota_enabled
                && initial_quota_used + session_bytes.load(Ordering::Relaxed) + write_buf.len() as u64
                    >= quota_limit_bytes
            {
                exit = StreamExit::QuotaReached;
                break;
            }

            let chunk_res = match tokio::time::timeout(Duration::from_secs(30), stream.next()).await {
                Ok(Some(res)) => res,
                Ok(None) => {
                    exit = StreamExit::StreamEnded;
                    break;
                }
                Err(_) => {
                    exit = StreamExit::TransientErr("Read timed out".to_string());
                    break;
                }
            };

            match chunk_res {
                Ok(chunk) => {
                    if !chunk.is_empty() {
                        attempt = 0;
                    }
                    let mut src = &chunk[..];
                    let mut completed = false;
                    while !src.is_empty() {
                        let space = WORKER_WRITE_BUF_BYTES.saturating_sub(write_buf.len());
                        let take = src.len().min(space);
                        write_buf.extend_from_slice(&src[..take]);
                        src = &src[take..];

                        if write_buf.len() >= WORKER_WRITE_BUF_BYTES
                            || last_flush.elapsed() >= Duration::from_millis(WORKER_FLUSH_INTERVAL_MS)
                        {
                            let (flushed, done) = tokio::task::block_in_place(|| {
                                flush_worker_buffer(
                                    file,
                                    part_path,
                                    idx,
                                    segs_shared,
                                    session_bytes,
                                    &mut cursor,
                                    &mut write_buf,
                                )
                            })?;
                            last_flush = Instant::now();
                            if flushed > 0 {
                                throttle.consume(flushed).await;
                                global_throttle.consume(flushed).await;
                            }
                            if done {
                                completed = true;
                                break;
                            }
                        }
                    }
                    if completed {
                        exit = StreamExit::Completed;
                        break;
                    }
                    if !write_buf.is_empty()
                        && last_flush.elapsed() >= Duration::from_millis(WORKER_FLUSH_INTERVAL_MS)
                    {
                        let (flushed, done) = tokio::task::block_in_place(|| {
                            flush_worker_buffer(
                                file,
                                part_path,
                                idx,
                                segs_shared,
                                session_bytes,
                                &mut cursor,
                                &mut write_buf,
                            )
                        })?;
                        last_flush = Instant::now();
                        if flushed > 0 {
                            throttle.consume(flushed).await;
                            global_throttle.consume(flushed).await;
                        }
                        if done {
                            exit = StreamExit::Completed;
                            break;
                        }
                    }
                }
                Err(e) => {
                    exit = StreamExit::TransientErr(e.to_string());
                    break;
                }
            }
        }

        // Centralized flush for every stream exit path (complete, pause, cancel, quota, error, EOF)
        if !write_buf.is_empty() {
            let (flushed, done) = tokio::task::block_in_place(|| {
                flush_worker_buffer(
                    file,
                    part_path,
                    idx,
                    segs_shared,
                    session_bytes,
                    &mut cursor,
                    &mut write_buf,
                )
            })?;
            if flushed > 0 && !matches!(exit, StreamExit::PausedOrCancelled) {
                throttle.consume(flushed).await;
                global_throttle.consume(flushed).await;
            }
            if done {
                exit = StreamExit::Completed;
            }
        }

        drop(_receiving_guard);

        let transient_err = match exit {
            StreamExit::Completed | StreamExit::PausedOrCancelled => {
                return Ok(SegmentOutcome::Done);
            }
            StreamExit::QuotaReached => {
                let mut segs = segs_shared.lock().unwrap();
                if let Some(s) = segs.get_mut(idx) {
                    if !s.is_complete() {
                        s.info = "Download limit reached".to_string();
                    }
                }
                return Ok(SegmentOutcome::Done);
            }
            StreamExit::StreamEnded => None,
            StreamExit::TransientErr(msg) => Some(msg),
        };

        // Check if complete after stream ends
        let remaining = {
            let mut segs = segs_shared.lock().unwrap();
            let s = &mut segs[idx];
            if cursor > s.end || s.is_complete() {
                s.info = "Completed".to_string();
                0
            } else {
                s.len().saturating_sub(s.downloaded)
            }
        };
        if remaining == 0 {
            return Ok(SegmentOutcome::Done);
        }

        attempt += 1;
        if attempt > max_retries {
            return Err(transient_err.unwrap_or_else(|| "Connection closed early".to_string()));
        }
        let delay = compute_retry_delay_secs(attempt, retry_base);
        {
            let mut segs = segs_shared.lock().unwrap();
            if let Some(s) = segs.get_mut(idx) {
                s.info = format!("Network lost — retrying in {delay}s ({attempt}/{max_retries})...");
            }
        }
        if !sleep_with_cancel(delay, control_rx).await {
            return Ok(SegmentOutcome::Done);
        }
    }
}

fn finalize_part_file(
    part_path: &PathBuf,
    save_path: &PathBuf,
    dup_action: DuplicateAction,
) -> Result<PathBuf, String> {
    let target = match dup_action {
        DuplicateAction::Overwrite => save_path.clone(),
        DuplicateAction::AutoRename | DuplicateAction::Ask => make_unique_path(save_path),
    };
    if dup_action == DuplicateAction::Overwrite && target.exists() {
        let _ = std::fs::remove_file(&target);
    }
    std::fs::rename(part_path, &target)
        .map_err(|e| format!("Cannot finalize downloaded file: {e}"))?;
    Ok(target)
}

pub fn format_preallocate_error(part_path: &std::path::Path, total: u64, err: &std::io::Error) -> String {
    if err.raw_os_error() == Some(112) {
        let loc = drive_or_dir_label(part_path);
        return format!("Not enough space on {loc} (need {})", crate::model::format_size(total));
    }
    format!("Cannot preallocate file: {err}")
}

fn worker_ramp_delay_ms(worker_id: usize) -> u64 {
    match worker_id {
        0 => 0,
        1..=3 => worker_id as u64 * 60,
        _ => (180 + (worker_id as u64 - 3) * 200).min(3000),
    }
}

fn smooth_rate_ema(prev: f64, raw: f64) -> f64 {
    if raw <= 0.0 {
        if prev < 1.0 {
            0.0
        } else {
            prev * 0.70
        }
    } else if prev <= 0.0 {
        raw
    } else {
        prev * 0.70 + raw * 0.30
    }
}

fn ytdlp_concurrent_fragments(default_max_conn: u32) -> u32 {
    default_max_conn.clamp(1, 16)
}

fn compute_rate(samples: &VecDeque<(Instant, u64)>) -> f64 {
    if samples.len() < 2 {
        return 0.0;
    }
    let (t0, b0) = samples.front().unwrap();
    let (t1, b1) = samples.back().unwrap();
    let dt = t1.duration_since(*t0).as_secs_f64();
    if dt <= 0.01 || b1 < b0 {
        return 0.0;
    }
    (b1 - b0) as f64 / dt
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{detect_category, format_eta, format_rate, format_size, format_size_3dec};

    #[test]
    fn test_filename_extraction_ascii_and_bengali() {
        let cd1 = r#"attachment; filename="3dicons-png-dynamic-1.0.0.zip""#;
        assert_eq!(
            extract_filename(Some(cd1), "https://example.com/file"),
            "3dicons-png-dynamic-1.0.0.zip"
        );

        let cd_utf8 = "attachment; filename*=UTF-8''%E0%A6%AC%E0%A6%B0%E0%A6%A3%E0%A6%A1%E0%A6%BE%E0%A6%B2%E0%A6%BE.pdf";
        assert_eq!(
            extract_filename(Some(cd_utf8), "https://example.com/dl?id=1"),
            "বরণডালা.pdf"
        );

        assert_eq!(
            extract_filename(None, "https://pub-123.r2.dev/archive/test%20file.zip?token=abc"),
            "test file.zip"
        );
    }

    #[test]
    fn test_category_detection() {
        let settings = AppSettings::default();
        assert_eq!(detect_category("3dicons.zip", &settings), "Compressed");
        assert_eq!(detect_category("বরণডালা.pdf", &settings), "Documents");
        assert_eq!(detect_category("song.mp3", &settings), "Music");
        assert_eq!(detect_category("Claude Setup.exe", &settings), "Programs");
        assert_eq!(detect_category("movie.mkv", &settings), "Video");
        assert_eq!(detect_category("data.unknown", &settings), "General");
    }

    #[test]
    fn test_segment_partitioning_and_work_stealing() {
        let total = 32_000_000u64;
        let mut segs = create_initial_segments(total, 16);
        assert_eq!(segs.len(), 16);
        assert_eq!(segs.first().unwrap().start, 0);
        assert_eq!(segs.last().unwrap().end, total - 1);
        let sum: u64 = segs.iter().map(|s| s.len()).sum();
        assert_eq!(sum, total);

        // Pretend segment 0 finished while remaining 2 MB segments are eligible for stealing
        segs[0].downloaded = segs[0].len();

        let stolen = steal_segment(&mut segs);
        assert!(stolen.is_some());
        assert_eq!(segs.len(), 17);
        let sum_after: u64 = segs.iter().map(|s| s.len()).sum();
        assert_eq!(sum_after, total);
    }

    #[test]
    fn test_formatting_helpers() {
        assert_eq!(format_size(15 * 1024 * 1024), "15.00 MB");
        assert_eq!(format_size_3dec(265_388 * 1024), "259.168 MB");
        assert_eq!(format_rate(2_057_000.0), "1.962 MB/sec");
        assert_eq!(format_eta(170), "2 min 50 sec");
        assert_eq!(format_eta(48), "48 sec");
        assert_eq!(format_eta(895), "14 min 55 sec");
    }

    #[test]
    fn test_content_range_parser() {
        assert_eq!(parse_content_range_total("bytes 0-0/1357200384"), Some(1357200384));
        assert_eq!(parse_content_range_total("bytes 0-0/*"), None);
    }

    #[test]
    fn test_excluded_sites_and_addresses() {
        let mut settings = AppSettings::default();
        assert!(settings.is_url_excluded("http://download.windowsupdate.com/patch.exe"));
        assert!(settings.is_url_excluded("https://fe2.update.microsoft.com/update.msu"));
        assert!(!settings.is_url_excluded("https://example.com/archive.zip"));
        assert!(settings.matches_capture_extension("https://example.com/archive.zip"));
        assert!(!settings.matches_capture_extension("https://download.windowsupdate.com/a.zip"));
        settings.file_types.excluded_addresses.push("https://cdn.blocked.org/".to_string());
        assert!(settings.is_url_excluded("https://cdn.blocked.org/file.exe"));
    }

    #[test]
    fn test_parse_yt_progress_line() {
        let p = parse_yt_progress_line("VEL|1048576|10485760|NA|2097152.5|4").unwrap();
        assert_eq!(p.0, 1048576);
        assert_eq!(p.1, Some(10485760));
        assert!((p.2 - 2097152.5).abs() < 1.0);
        assert_eq!(p.3, Some(4));

        let est = parse_yt_progress_line("VEL|500|NA|2000|1000|NA").unwrap();
        assert_eq!(est.0, 500);
        assert_eq!(est.1, Some(2000));
        assert!((est.2 - 1000.0).abs() < 1.0);
        assert_eq!(est.3, None);

        assert!(parse_yt_progress_line("[download] 10% of 50MiB").is_none());
    }

    #[tokio::test]
    async fn test_shared_throttle_disabled_and_enabled() {
        let limit = Arc::new(AtomicU64::new(0));
        let throttle = SharedThrottle::new(limit.clone());

        let t0 = Instant::now();
        throttle.consume(15 * 1024).await;
        assert!(t0.elapsed() < Duration::from_millis(100));

        limit.store(10, Ordering::Relaxed);
        let t1 = Instant::now();
        throttle.consume(15 * 1024).await;
        assert!(t1.elapsed() >= Duration::from_millis(200));
    }

    #[test]
    fn test_retry_backoff_and_status_classification() {
        assert_eq!(compute_retry_delay_secs(1, 2), 2);
        assert_eq!(compute_retry_delay_secs(2, 2), 4);
        assert_eq!(compute_retry_delay_secs(3, 2), 8);
        assert_eq!(compute_retry_delay_secs(4, 2), 16);
        assert_eq!(compute_retry_delay_secs(5, 2), 30);
        assert_eq!(compute_retry_delay_secs(10, 2), 30);

        assert!(is_retryable_status(StatusCode::REQUEST_TIMEOUT));
        assert!(is_retryable_status(StatusCode::TOO_MANY_REQUESTS));
        assert!(is_retryable_status(StatusCode::INTERNAL_SERVER_ERROR));
        assert!(is_retryable_status(StatusCode::BAD_GATEWAY));
        assert!(is_retryable_status(StatusCode::SERVICE_UNAVAILABLE));
        assert!(!is_retryable_status(StatusCode::UNAUTHORIZED));
        assert!(!is_retryable_status(StatusCode::FORBIDDEN));
        assert!(!is_retryable_status(StatusCode::NOT_FOUND));
        assert!(!is_retryable_status(StatusCode::GONE));
    }

    #[tokio::test]
    async fn test_sleep_with_cancel_aborts_immediately() {
        let (tx, rx) = watch::channel(ControlSignal::Run);
        let h = tokio::spawn(async move {
            let t0 = Instant::now();
            let ok = sleep_with_cancel(10, &rx).await;
            (ok, t0.elapsed())
        });
        tokio::time::sleep(Duration::from_millis(60)).await;
        let _ = tx.send(ControlSignal::Pause);
        let (ok, elapsed) = h.await.unwrap();
        assert!(!ok);
        assert!(elapsed < Duration::from_secs(2));
    }

    #[test]
    fn test_validate_segment_response() {
        assert!(validate_segment_response(StatusCode::PARTIAL_CONTENT, 1024, Some("bytes 1024-2047/4096")).is_ok());
        assert!(validate_segment_response(StatusCode::PARTIAL_CONTENT, 0, None).is_ok());
        assert_eq!(
            validate_segment_response(StatusCode::PARTIAL_CONTENT, 1024, Some("bytes 0-2047/4096")).unwrap_err().0,
            false
        );
        assert!(validate_segment_response(StatusCode::OK, 0, None).is_ok());
        let err = validate_segment_response(StatusCode::OK, 1024, None).unwrap_err();
        assert!(!err.0);
        assert!(err.1.contains("ignored Range"));
        assert!(validate_segment_response(StatusCode::SERVICE_UNAVAILABLE, 1024, None).unwrap_err().0);
        assert!(!validate_segment_response(StatusCode::NOT_FOUND, 1024, None).unwrap_err().0);
    }

    #[test]
    fn test_build_ytdlp_proxy_url() {
        let mut s = AppSettings::default();
        assert!(build_ytdlp_proxy_url(&s).is_none());

        s.proxy.mode = ProxyMode::Manual;
        s.proxy.host = "proxy.local".to_string();
        s.proxy.port = "3128".to_string();
        s.proxy.username = "user@one".to_string();
        s.proxy.password = "p:w/1".to_string();
        let u = build_ytdlp_proxy_url(&s).unwrap();
        assert_eq!(u, "http://user%40one:p%3Aw%2F1@proxy.local:3128");

        s.proxy.use_socks = true;
        s.proxy.socks_v5 = true;
        s.proxy.socks_host = "127.0.0.1".to_string();
        s.proxy.socks_port = "1080".to_string();
        s.proxy.username.clear();
        s.proxy.password.clear();
        assert_eq!(build_ytdlp_proxy_url(&s).unwrap(), "socks5://127.0.0.1:1080");
    }

    #[test]
    fn test_format_preallocate_error() {
        let disk_full = std::io::Error::from_raw_os_error(112);
        let msg = format_preallocate_error(
            std::path::Path::new(r"g:\game.zip.vdm.part"),
            22_673_881_121,
            &disk_full,
        );
        assert_eq!(msg, "Not enough space on G:\\ (need 21.12 GB)");
        let other = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        assert!(format_preallocate_error(std::path::Path::new(r"D:\a.part"), 100, &other)
            .starts_with("Cannot preallocate file:"));
    }

    #[test]
    fn test_retry_after_and_try_retire_worker() {
        assert_eq!(parse_retry_after_secs(Some("5")), Some(5));
        assert_eq!(parse_retry_after_secs(Some("0")), Some(2));
        assert_eq!(parse_retry_after_secs(Some("120")), Some(60));
        assert_eq!(parse_retry_after_secs(Some("not-a-num")), None);
        assert_eq!(parse_retry_after_secs(None), None);

        let live = AtomicUsize::new(3);
        assert!(try_retire_worker(&live));
        assert_eq!(live.load(Ordering::Relaxed), 2);
        assert!(try_retire_worker(&live));
        assert_eq!(live.load(Ordering::Relaxed), 1);
        assert!(!try_retire_worker(&live));
        assert_eq!(live.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn test_headers_identity_and_download_client() {
        let s = AppSettings::default();
        let hdrs = build_headers("https://example.com/file.zip", &s, &ExtraRequestHeaders::default());
        assert_eq!(
            hdrs.get(ACCEPT_ENCODING).and_then(|v| v.to_str().ok()),
            Some("identity")
        );
        assert!(build_download_client(&s).is_ok());
    }

    #[test]
    fn test_escape_ytdlp_output_path() {
        let p = std::path::Path::new(r"D:\Videos\100% Working [1080p].mp4");
        assert_eq!(
            escape_ytdlp_output_path(p),
            r"D:\Videos\100%% Working [1080p].mp4"
        );
    }

    #[tokio::test]
    async fn test_restart_or_resume_replaces_active_task() {
        let handle = tokio::runtime::Handle::current();
        let mgr = DownloadManager::new(handle);
        let id = Uuid::new_v4();
        let tmp_dir = std::env::temp_dir().join(format!("vel_restart_test_{}", id.simple()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let save_path = tmp_dir.join("test.bin");
        let item = DownloadItem {
            id,
            url: "http://127.0.0.1:1/never".to_string(),
            final_url: None,
            file_name: "test.bin".to_string(),
            save_path,
            category: "General".to_string(),
            description: String::new(),
            total_size: None,
            downloaded: 0,
            status: DownloadStatus::Connecting,
            resume_capable: false,
            transfer_rate_bps: 0.0,
            eta_secs: None,
            last_try: Local::now(),
            queue_name: None,
            segments: Vec::new(),
            speed_limit: crate::model::SpeedLimitConfig::default(),
            completion_opts: crate::model::CompletionOptions::default(),
            referer: None,
            user_agent: None,
            cookies: None,
            auth_user: None,
            auth_pass: None,
            yt_watch_url: None,
            yt_height: None,
            yt_audio_only: false,
            yt_itag: None,
        };
        let mut settings = AppSettings::default();
        settings.connection.auto_retry_enabled = false;
        mgr.start_or_resume(item.clone(), settings.clone());
        assert!(mgr.is_running(id));
        mgr.restart_or_resume(item.clone(), settings, true);
        assert!(mgr.is_running(id));
        mgr.cancel(id);
        tokio::time::sleep(Duration::from_millis(80)).await;
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_detect_media_platform_and_youtube() {
        assert_eq!(detect_media_platform("https://www.youtube.com/watch?v=abc"), "YouTube");
        assert_eq!(detect_media_platform("https://youtu.be/abc"), "YouTube");
        assert!(is_youtube_url("https://m.youtube.com/shorts/xyz"));
        assert_eq!(detect_media_platform("https://www.facebook.com/reel/123"), "Facebook");
        assert_eq!(detect_media_platform("https://fb.watch/abc123/"), "Facebook");
        assert_eq!(detect_media_platform("https://www.instagram.com/reel/Cx123/"), "Instagram");
        assert_eq!(detect_media_platform("https://www.tiktok.com/@user/video/12345"), "TikTok");
        assert_eq!(detect_media_platform("https://x.com/user/status/999"), "X");
        assert_eq!(detect_media_platform("https://twitter.com/user/status/999"), "X");
        assert_eq!(detect_media_platform("https://example.com/video.mp4"), "Video");
        assert!(!is_youtube_url("https://x.com/user/status/999"));
        assert!(!is_youtube_url("not-a-url"));
    }

    #[test]
    fn test_build_netscape_cookies_and_sanitization() {
        let ig = build_netscape_cookies(
            "https://www.instagram.com/reel/Cx123/",
            "sessionid=abc\t123; ds_user_id=42\r\n; =ignored; empty=",
        )
        .unwrap();
        assert!(ig.starts_with("# Netscape HTTP Cookie File\n"));
        assert!(ig.contains(".instagram.com\tTRUE\t/\tTRUE\t0\tsessionid\tabc123\n"));
        assert!(ig.contains(".instagram.com\tTRUE\t/\tTRUE\t0\tds_user_id\t42\n"));
        assert!(!ig.contains("ignored"));

        let x_ck = build_netscape_cookies(
            "https://x.com/user/status/123",
            "auth_token=tok123; ct0=csrf456",
        )
        .unwrap();
        assert!(x_ck.contains(".x.com\tTRUE\t/\tTRUE\t0\tauth_token\ttok123\n"));
        assert!(x_ck.contains(".twitter.com\tTRUE\t/\tTRUE\t0\tauth_token\ttok123\n"));
        assert!(x_ck.contains(".x.com\tTRUE\t/\tTRUE\t0\tct0\tcsrf456\n"));
        assert!(x_ck.contains(".twitter.com\tTRUE\t/\tTRUE\t0\tct0\tcsrf456\n"));

        assert!(build_netscape_cookies("invalid-url", "a=b").is_none());
        assert!(build_netscape_cookies("https://www.tiktok.com/@u/video/1", "   ; =x").is_none());
    }

    #[test]
    fn test_flush_worker_buffer_normal_and_truncated_end() {
        let id = Uuid::new_v4();
        let tmp_dir = std::env::temp_dir().join(format!("vel_flush_test_{}", id.simple()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let part_path = tmp_dir.join("part.bin");
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(true)
            .open(&part_path)
            .unwrap();
        // Sentinel bytes so we can verify nothing is written past truncated end
        write_at_offset(&file, 0, &vec![0xAAu8; 32]).unwrap();

        let segs_shared = Arc::new(Mutex::new(vec![SegmentProgress {
            id: 1,
            start: 0,
            end: 19,
            downloaded: 0,
            info: "Receiving data...".to_string(),
        }]));
        let session_bytes = Arc::new(AtomicU64::new(0));
        let mut write_offset = 0u64;

        // 1. Normal flush of 8 bytes
        let mut buf = b"ABCDEFGH".to_vec();
        let (written, done) = flush_worker_buffer(
            &file,
            &part_path,
            0,
            &segs_shared,
            &session_bytes,
            &mut write_offset,
            &mut buf,
        )
        .unwrap();
        assert_eq!(written, 8);
        assert!(!done);
        assert!(buf.is_empty());
        assert_eq!(write_offset, 8);
        assert_eq!(session_bytes.load(Ordering::Relaxed), 8);
        assert_eq!(segs_shared.lock().unwrap()[0].downloaded, 8);

        // 2. Simulate work-stealing shrinking seg.end from 19 to 11 (only 4 bytes left: 8..=11)
        segs_shared.lock().unwrap()[0].end = 11;
        buf = b"1234567890".to_vec();
        let (written, done) = flush_worker_buffer(
            &file,
            &part_path,
            0,
            &segs_shared,
            &session_bytes,
            &mut write_offset,
            &mut buf,
        )
        .unwrap();
        assert_eq!(written, 4);
        assert!(done);
        assert!(buf.is_empty());
        assert_eq!(write_offset, 12);
        assert_eq!(session_bytes.load(Ordering::Relaxed), 12);
        {
            let segs = segs_shared.lock().unwrap();
            assert_eq!(segs[0].downloaded, segs[0].len());
            assert_eq!(segs[0].info, "Completed");
        }

        // 3. Subsequent flush past seg.end writes 0 bytes and leaves sentinel intact
        buf = b"ZZZZ".to_vec();
        let (written, done) = flush_worker_buffer(
            &file,
            &part_path,
            0,
            &segs_shared,
            &session_bytes,
            &mut write_offset,
            &mut buf,
        )
        .unwrap();
        assert_eq!(written, 0);
        assert!(done);
        assert!(buf.is_empty());
        assert_eq!(session_bytes.load(Ordering::Relaxed), 12);

        drop(file);
        let data = std::fs::read(&part_path).unwrap();
        assert_eq!(&data[..12], b"ABCDEFGH1234");
        assert!(data[12..32].iter().all(|&b| b == 0xAA));
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_worker_ramp_delay_ms() {
        assert_eq!(worker_ramp_delay_ms(0), 0);
        assert_eq!(worker_ramp_delay_ms(1), 60);
        assert_eq!(worker_ramp_delay_ms(2), 120);
        assert_eq!(worker_ramp_delay_ms(3), 180);
        assert_eq!(worker_ramp_delay_ms(4), 380);
        assert_eq!(worker_ramp_delay_ms(5), 580);
        assert_eq!(worker_ramp_delay_ms(31), 3000);
    }

    #[test]
    fn test_smooth_rate_ema() {
        assert_eq!(smooth_rate_ema(0.0, 0.0), 0.0);
        assert_eq!(smooth_rate_ema(0.0, 1000.0), 1000.0);
        assert!((smooth_rate_ema(1000.0, 2000.0) - 1300.0).abs() < 1e-6);
        assert!((smooth_rate_ema(1000.0, 0.0) - 700.0).abs() < 1e-6);
        assert_eq!(smooth_rate_ema(0.5, 0.0), 0.0);
    }

    #[test]
    fn test_ytdlp_concurrent_fragments() {
        assert_eq!(ytdlp_concurrent_fragments(0), 1);
        assert_eq!(ytdlp_concurrent_fragments(1), 1);
        assert_eq!(ytdlp_concurrent_fragments(8), 8);
        assert_eq!(ytdlp_concurrent_fragments(16), 16);
        assert_eq!(ytdlp_concurrent_fragments(32), 16);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn test_local_range_server_pause_resume_byte_exact() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let total_len: usize = 4 * 1024 * 1024;
        let payload: Arc<Vec<u8>> = Arc::new(
            (0..total_len)
                .map(|i| ((i.wrapping_mul(31) ^ (i >> 7) ^ 0x5A) & 0xFF) as u8)
                .collect(),
        );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let payload_srv = payload.clone();

        let server_task = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let data = payload_srv.clone();
                tokio::spawn(async move {
                    let mut req_buf = Vec::with_capacity(2048);
                    let mut tmp = [0u8; 1024];
                    loop {
                        match socket.read(&mut tmp).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => {
                                req_buf.extend_from_slice(&tmp[..n]);
                                if req_buf.windows(4).any(|w| w == b"\r\n\r\n")
                                    || req_buf.len() > 8192
                                {
                                    break;
                                }
                            }
                        }
                    }
                    let req = String::from_utf8_lossy(&req_buf);
                    let is_head = req.starts_with("HEAD ");
                    let total = data.len() as u64;
                    let mut range_hdr: Option<(u64, u64)> = None;
                    for line in req.lines().skip(1) {
                        if let Some((k, v)) = line.split_once(':') {
                            if k.trim().eq_ignore_ascii_case("range") {
                                if let Some(spec) = v.trim().strip_prefix("bytes=") {
                                    if let Some((s_str, e_str)) = spec.split_once('-') {
                                        if let Ok(s) = s_str.trim().parse::<u64>() {
                                            let e = if e_str.trim().is_empty() {
                                                total.saturating_sub(1)
                                            } else {
                                                e_str
                                                    .trim()
                                                    .parse::<u64>()
                                                    .unwrap_or(total.saturating_sub(1))
                                                    .min(total.saturating_sub(1))
                                            };
                                            if s <= e && s < total {
                                                range_hdr = Some((s, e));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    let (start, end, status_line, content_range_hdr) = match range_hdr {
                        Some((s, e)) => (
                            s,
                            e,
                            "HTTP/1.1 206 Partial Content",
                            format!("Content-Range: bytes {s}-{e}/{total}\r\n"),
                        ),
                        None => (
                            0,
                            total.saturating_sub(1),
                            "HTTP/1.1 200 OK",
                            String::new(),
                        ),
                    };
                    let body_len = end - start + 1;
                    let resp_hdr = format!(
                        "{status_line}\r\nAccept-Ranges: bytes\r\n{content_range_hdr}Content-Length: {body_len}\r\nConnection: close\r\n\r\n"
                    );
                    if socket.write_all(resp_hdr.as_bytes()).await.is_err() {
                        return;
                    }
                    if is_head {
                        return;
                    }

                    let mut pos = start as usize;
                    let end_excl = (end + 1) as usize;
                    while pos < end_excl {
                        let chunk_end = (pos + 16 * 1024).min(end_excl);
                        if socket.write_all(&data[pos..chunk_end]).await.is_err() {
                            return;
                        }
                        pos = chunk_end;
                        if end_excl - pos > 0 {
                            tokio::time::sleep(Duration::from_millis(6)).await;
                        }
                    }
                });
            }
        });

        let handle = tokio::runtime::Handle::current();
        let mgr = DownloadManager::new(handle);
        let id = Uuid::new_v4();
        let tmp_dir = std::env::temp_dir().join(format!("vel_range_test_{}", id.simple()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let save_path = tmp_dir.join("payload.bin");

        let mut item = DownloadItem {
            id,
            url: format!("http://{addr}/payload.bin"),
            final_url: None,
            file_name: "payload.bin".to_string(),
            save_path: save_path.clone(),
            category: "General".to_string(),
            description: String::new(),
            total_size: None,
            downloaded: 0,
            status: DownloadStatus::Connecting,
            resume_capable: true,
            transfer_rate_bps: 0.0,
            eta_secs: None,
            last_try: Local::now(),
            queue_name: None,
            segments: Vec::new(),
            speed_limit: crate::model::SpeedLimitConfig::default(),
            completion_opts: crate::model::CompletionOptions::default(),
            referer: None,
            user_agent: None,
            cookies: None,
            auth_user: None,
            auth_pass: None,
            yt_watch_url: None,
            yt_height: None,
            yt_audio_only: false,
            yt_itag: None,
        };
        let mut settings = AppSettings::default();
        settings.connection.default_max_conn = 4;
        settings.connection.auto_retry_enabled = false;

        let mut pause_thresholds = [512 * 1024u64, 2 * 1024 * 1024u64].into_iter();
        let mut next_pause = pause_thresholds.next();

        let completed_ok = loop {
            mgr.start_or_resume(item.clone(), settings.clone());
            let mut paused_now = false;
            let mut finished_snap: Option<LiveSnapshot> = None;
            let deadline = Instant::now() + Duration::from_secs(30);

            loop {
                assert!(Instant::now() < deadline, "download test timed out");
                tokio::time::sleep(Duration::from_millis(25)).await;
                for (tid, snap, is_fin) in mgr.poll_snapshots() {
                    if tid != id {
                        continue;
                    }
                    if !paused_now {
                        if let Some(th) = next_pause {
                            if snap.downloaded >= th && !is_fin {
                                mgr.pause(id);
                                paused_now = true;
                                next_pause = pause_thresholds.next();
                            }
                        }
                    }
                    if is_fin {
                        finished_snap = Some(snap);
                        break;
                    }
                }
                if finished_snap.is_some() {
                    break;
                }
            }

            let snap = finished_snap.unwrap();
            item.segments = snap.segments;
            item.downloaded = snap.downloaded;
            item.total_size = snap.total_size;
            item.resume_capable = snap.resume_capable;
            item.status = snap.status.clone();

            match snap.status {
                DownloadStatus::Complete => break true,
                DownloadStatus::Paused => continue,
                other => panic!("unexpected download status: {other:?}"),
            }
        };

        assert!(completed_ok);
        assert!(next_pause.is_none(), "expected both pause/resume cycles to trigger");
        let got = std::fs::read(&save_path).unwrap();
        assert_eq!(got.len(), payload.len());
        assert_eq!(got, *payload);

        server_task.abort();
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}

pub fn escape_ytdlp_output_path(path: &std::path::Path) -> String {
    path.to_string_lossy().replace('%', "%%")
}

pub fn detect_media_platform(url: &str) -> &'static str {
    let host = match Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
    {
        Some(h) => h,
        None => return "Video",
    };
    let is_domain = |d: &str| host == d || host.ends_with(&format!(".{d}"));
    if is_domain("youtube.com") || is_domain("youtu.be") {
        "YouTube"
    } else if is_domain("facebook.com") || is_domain("fb.watch") {
        "Facebook"
    } else if is_domain("instagram.com") {
        "Instagram"
    } else if is_domain("tiktok.com") {
        "TikTok"
    } else if is_domain("x.com") || is_domain("twitter.com") {
        "X"
    } else {
        "Video"
    }
}

pub fn is_youtube_url(url: &str) -> bool {
    detect_media_platform(url) == "YouTube"
}

fn build_netscape_cookies(target_url: &str, cookie_header: &str) -> Option<String> {
    let host = Url::parse(target_url).ok()?.host_str()?.to_ascii_lowercase();
    let clean_host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .or_else(|| host.strip_prefix("web."))
        .unwrap_or(&host);

    let domains: Vec<String> = if host == "x.com"
        || host.ends_with(".x.com")
        || host == "twitter.com"
        || host.ends_with(".twitter.com")
    {
        vec![".x.com".to_string(), ".twitter.com".to_string()]
    } else {
        vec![format!(".{clean_host}")]
    };

    let mut out = String::from("# Netscape HTTP Cookie File\n");
    let mut count = 0usize;
    for pair in cookie_header.split(';') {
        let Some((raw_name, raw_val)) = pair.split_once('=') else {
            continue;
        };
        let name = raw_name.replace(['\r', '\n', '\t'], "").trim().to_string();
        let val = raw_val.replace(['\r', '\n', '\t'], "").trim().to_string();
        if name.is_empty() {
            continue;
        }
        for domain in &domains {
            out.push_str(&format!("{domain}\tTRUE\t/\tTRUE\t0\t{name}\t{val}\n"));
            count += 1;
        }
    }

    if count == 0 {
        None
    } else {
        Some(out)
    }
}

struct TempCookieFile(PathBuf);

impl Drop for TempCookieFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn parse_yt_progress_line(line: &str) -> Option<(u64, Option<u64>, f64, Option<u64>)> {
    let trimmed = line.trim();
    if !trimmed.starts_with("VEL|") {
        return None;
    }
    let parts: Vec<&str> = trimmed.split('|').collect();
    if parts.len() < 6 {
        return None;
    }
    let parse_opt_u64 = |s: &str| -> Option<u64> {
        let t = s.trim();
        if t.is_empty() || t == "NA" || t == "None" {
            return None;
        }
        t.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| v.round() as u64)
    };
    let downloaded = parse_opt_u64(parts[1]).unwrap_or(0);
    let total = parse_opt_u64(parts[2]).or_else(|| parse_opt_u64(parts[3]));
    let speed = parts[4].trim().parse::<f64>().ok().filter(|v| *v >= 0.0).unwrap_or(0.0);
    let eta = parse_opt_u64(parts[5]);
    Some((downloaded, total, speed, eta))
}

async fn run_ytdlp_download_job(
    item: DownloadItem,
    settings: AppSettings,
    client: Client,
    mut control_rx: watch::Receiver<ControlSignal>,
    global_throttle: SharedThrottle,
    snapshot: Arc<Mutex<LiveSnapshot>>,
) -> Result<(), String> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};

    let set_stage = |msg: &str| {
        let mut s = snapshot.lock().unwrap();
        s.status = DownloadStatus::Connecting;
        s.segments = vec![SegmentProgress {
            id: 1,
            start: 0,
            end: s.total_size.unwrap_or(0),
            downloaded: s.downloaded,
            info: msg.to_string(),
        }];
    };

    let is_yt = item.yt_watch_url.is_some();
    let target_url = item.yt_watch_url.clone().unwrap_or_else(|| item.url.clone());
    let platform = detect_media_platform(&target_url);
    let is_youtube = is_youtube_url(&target_url);

    set_stage(&format!("Preparing {platform} download engine..."));
    let yt_dlp_path = crate::storage::ensure_yt_dlp(&client).await?;

    let need_ffmpeg = is_yt
        && ((item.yt_audio_only && !is_youtube)
            || (!item.yt_audio_only && item.yt_height.unwrap_or(1080) > 360));
    let ffmpeg_dir = if need_ffmpeg {
        set_stage("Preparing FFmpeg for HD merge (first time only)...");
        crate::storage::ensure_ffmpeg(&client)
            .await
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    } else {
        crate::storage::find_ffmpeg().and_then(|p| p.parent().map(|d| d.to_path_buf()))
    };

    if let Some(parent) = item.save_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }

    let fmt_sel = if item.yt_audio_only {
        if is_youtube {
            "bestaudio[ext=m4a]/bestaudio".to_string()
        } else {
            "bestaudio[ext=m4a]/bestaudio/best".to_string()
        }
    } else if let Some(h) = item.yt_height {
        if h > 360 && ffmpeg_dir.is_some() {
            format!("bestvideo[height<={h}][ext=mp4]+bestaudio[ext=m4a]/bestvideo[height<={h}]+bestaudio/best[height<={h}][ext=mp4]/best[height<={h}]/best")
        } else {
            format!("best[height<={h}][ext=mp4]/best[height<={h}]/best")
        }
    } else if ffmpeg_dir.is_some() {
        "bestvideo[ext=mp4]+bestaudio[ext=m4a]/bestvideo+bestaudio/best".to_string()
    } else {
        "best[ext=mp4]/best".to_string()
    };

    let mut cmd = tokio::process::Command::new(&yt_dlp_path);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }

    let concurrent_frags = ytdlp_concurrent_fragments(settings.connection.default_max_conn).to_string();
    cmd.arg("--newline")
        .arg("--progress")
        .arg("--no-playlist")
        .arg("--concurrent-fragments")
        .arg(&concurrent_frags)
        .arg("--progress-template")
        .arg("download:VEL|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s")
        .arg("-f")
        .arg(&fmt_sel)
        .arg("-o")
        .arg(escape_ytdlp_output_path(&item.save_path));

    if !item.yt_audio_only && ffmpeg_dir.is_some() {
        cmd.arg("--merge-output-format").arg("mp4");
    } else if item.yt_audio_only && !is_youtube && ffmpeg_dir.is_some() {
        cmd.arg("--extract-audio").arg("--audio-format").arg("m4a");
    }
    if settings.connection.auto_retry_enabled {
        let r = settings.connection.auto_retry_max_attempts.max(1).to_string();
        cmd.arg("--retries")
            .arg(&r)
            .arg("--fragment-retries")
            .arg(&r)
            .arg("--retry-sleep")
            .arg("exp=2:30");
    }
    let item_limit = if item.speed_limit.enabled && item.speed_limit.max_kb_per_sec > 0 {
        Some(item.speed_limit.max_kb_per_sec)
    } else {
        None
    };
    let glob_limit = {
        let v = global_throttle.limit_kbps.load(Ordering::Relaxed);
        if v > 0 { Some(v) } else { None }
    };
    let eff_limit = match (item_limit, glob_limit) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    if let Some(kbps) = eff_limit {
        cmd.arg("--limit-rate").arg(format!("{kbps}K"));
    }
    if let Some(ref fdir) = ffmpeg_dir {
        cmd.arg("--ffmpeg-location").arg(fdir.to_string_lossy().to_string());
    }
    if let Some(ref ua) = item.user_agent {
        if !ua.trim().is_empty() {
            cmd.arg("--user-agent").arg(ua.trim());
        }
    }
    if let Some(ref rf) = item.referer {
        if !rf.trim().is_empty() {
            cmd.arg("--add-header").arg(format!("Referer: {}", rf.trim()));
        }
    }
    let mut _temp_cookie_file: Option<TempCookieFile> = None;
    if let Some(ref ck) = item.cookies {
        if !ck.trim().is_empty() {
            if is_yt && !is_youtube {
                if let Some(netscape) = build_netscape_cookies(&target_url, ck) {
                    let ck_path =
                        std::env::temp_dir().join(format!("vel_ck_{}.txt", item.id.simple()));
                    if std::fs::write(&ck_path, netscape).is_ok() {
                        cmd.arg("--cookies").arg(&ck_path);
                        _temp_cookie_file = Some(TempCookieFile(ck_path));
                    }
                }
            } else if !is_yt {
                cmd.arg("--add-header").arg(format!("Cookie: {}", ck.trim()));
            }
        }
    }
    if let Some(proxy_url) = build_ytdlp_proxy_url(&settings) {
        cmd.arg("--proxy").arg(proxy_url);
    }

    cmd.arg(&target_url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    set_stage("Starting download stream...");
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start yt-dlp: {e}"))?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut out_lines = stdout.map(|s| BufReader::new(s).lines());
    let mut err_lines = stderr.map(|s| BufReader::new(s).lines());
    let mut last_err = String::new();
    let mut last_downloaded = 0u64;
    let mut cancelled_or_paused = false;

    loop {
        tokio::select! {
            _ = control_rx.changed() => {
                let sig = *control_rx.borrow();
                if sig == ControlSignal::Pause || sig == ControlSignal::Cancel {
                    let _ = child.kill().await;
                    if sig == ControlSignal::Cancel {
                        let mut part_os = item.save_path.as_os_str().to_os_string();
                        part_os.push(".part");
                        let _ = std::fs::remove_file(PathBuf::from(part_os));
                    }
                    let mut s = snapshot.lock().unwrap();
                    s.status = DownloadStatus::Paused;
                    if sig == ControlSignal::Cancel {
                        s.downloaded = 0;
                        s.segments.clear();
                        s.reset_segments = true;
                    }
                    s.transfer_rate_bps = 0.0;
                    s.eta_secs = None;
                    cancelled_or_paused = true;
                    break;
                }
            }
            line_res = async {
                match out_lines.as_mut() {
                    Some(r) => r.next_line().await,
                    None => std::future::pending().await,
                }
            } => {
                match line_res {
                    Ok(Some(line)) => {
                        if let Some((dl, tot, spd, eta)) = parse_yt_progress_line(&line) {
                            let mut s = snapshot.lock().unwrap();
                            s.status = DownloadStatus::Downloading;
                            if dl > last_downloaded {
                                s.quota_delta_bytes += dl - last_downloaded;
                                last_downloaded = dl;
                            }
                            s.downloaded = dl;
                            if let Some(t) = tot {
                                s.total_size = Some(t);
                            }
                            s.transfer_rate_bps = spd;
                            s.eta_secs = eta;
                            s.segments = vec![SegmentProgress {
                                id: 1,
                                start: 0,
                                end: s.total_size.unwrap_or(dl).saturating_sub(1),
                                downloaded: dl,
                                info: "Receiving data...".to_string(),
                            }];
                        } else if line.contains("[Merger]") || line.contains("[ExtractAudio]") {
                            let mut s = snapshot.lock().unwrap();
                            s.segments = vec![SegmentProgress {
                                id: 1,
                                start: 0,
                                end: s.total_size.unwrap_or(s.downloaded).saturating_sub(1),
                                downloaded: s.downloaded,
                                info: "Merging video & audio...".to_string(),
                            }];
                        }
                    }
                    Ok(None) => {
                        out_lines = None;
                    }
                    Err(_) => {
                        out_lines = None;
                    }
                }
            }
            err_res = async {
                match err_lines.as_mut() {
                    Some(r) => r.next_line().await,
                    None => std::future::pending().await,
                }
            } => {
                match err_res {
                    Ok(Some(line)) => {
                        let t = line.trim();
                        if !t.is_empty() {
                            last_err = t.to_string();
                        }
                    }
                    Ok(None) | Err(_) => {
                        err_lines = None;
                    }
                }
            }
        }

        if out_lines.is_none() && err_lines.is_none() {
            break;
        }
    }

    if cancelled_or_paused {
        return Ok(());
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("yt-dlp wait error: {e}"))?;
    if !status.success() {
        return Err(if last_err.is_empty() {
            format!("{platform} download failed (exit {})", status)
        } else {
            last_err
        });
    }

    let final_size = tokio::fs::metadata(&item.save_path)
        .await
        .map(|m| m.len())
        .ok();
    let mut s = snapshot.lock().unwrap();
    s.status = DownloadStatus::Complete;
    s.final_path = Some(item.save_path.clone());
    if let Some(sz) = final_size {
        s.downloaded = sz;
        s.total_size = Some(sz);
    }
    s.transfer_rate_bps = 0.0;
    s.eta_secs = None;
    s.completed_now = true;
    s.segments = vec![SegmentProgress {
        id: 1,
        start: 0,
        end: s.total_size.unwrap_or(s.downloaded).saturating_sub(1),
        downloaded: s.downloaded,
        info: "Complete".to_string(),
    }];
    Ok(())
}
