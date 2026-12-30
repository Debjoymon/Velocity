use crate::model::AppSettings;
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const MAX_HTTP_REQUEST_BYTES: usize = 2 * 1024 * 1024; // 2 MB cap for large cookies/batch links

#[derive(Debug, Clone)]
pub struct CaptureRequest {
    pub url: String,
    pub filename: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub yt_watch_url: Option<String>,
    pub yt_height: Option<u32>,
    pub yt_audio_only: bool,
    pub yt_itag: Option<u32>,
    pub content_length: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BatchLinkItem {
    pub url: String,
    pub text: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BatchCaptureRequest {
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
    pub links: Vec<BatchLinkItem>,
}

#[derive(Debug, Deserialize)]
struct BrowserCapturePayload {
    url: String,
    filename: Option<String>,
    referrer: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    cookies: Option<String>,
    #[serde(default)]
    yt_watch_url: Option<String>,
    #[serde(default)]
    yt_height: Option<u32>,
    #[serde(default)]
    yt_audio_only: bool,
    #[serde(default)]
    yt_itag: Option<u32>,
    #[serde(default)]
    content_length: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct BatchCapturePayload {
    referrer: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    cookies: Option<String>,
    links: Vec<BatchLinkItem>,
}

async fn read_full_http_request(socket: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(8192);
    let mut chunk = [0u8; 8192];
    let mut header_end: Option<usize> = None;
    let mut content_length: usize = 0;

    loop {
        let n = socket.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.len() > MAX_HTTP_REQUEST_BYTES {
            return None;
        }

        if header_end.is_none() {
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                header_end = Some(pos + 4);
                let header_str = String::from_utf8_lossy(&buf[..pos]);
                for line in header_str.lines() {
                    if let Some((k, v)) = line.split_once(':') {
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            content_length = v.trim().parse::<usize>().unwrap_or(0);
                            if content_length > MAX_HTTP_REQUEST_BYTES {
                                return None;
                            }
                        }
                    }
                }
            }
        }

        if let Some(hend) = header_end {
            if buf.len() >= hend + content_length {
                break;
            }
        }
    }

    if buf.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

pub fn extract_origin_header(raw_http: &str) -> Option<&str> {
    let header_block = raw_http
        .split_once("\r\n\r\n")
        .map(|(h, _)| h)
        .unwrap_or(raw_http);
    for line in header_block.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("origin") {
                let val = v.trim();
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

pub fn is_allowed_origin(origin: Option<&str>) -> bool {
    let Some(o) = origin else {
        return true;
    };
    if o.contains('\r') || o.contains('\n') {
        return false;
    }
    let low = o.to_ascii_lowercase();
    low.starts_with("chrome-extension://")
        || low.starts_with("moz-extension://")
        || low.starts_with("extension://")
        || low.starts_with("edge-extension://")
        || low.starts_with("http://127.0.0.1")
        || low.starts_with("http://localhost")
}

pub fn spawn_capture_bridge(
    runtime: tokio::runtime::Handle,
    port: u16,
    enabled_flag: Arc<AtomicBool>,
    settings_shared: Arc<Mutex<AppSettings>>,
    tx: mpsc::UnboundedSender<CaptureRequest>,
    batch_tx: mpsc::UnboundedSender<BatchCaptureRequest>,
) {
    runtime.spawn(async move {
        let addr = format!("127.0.0.1:{port}");
        let Ok(listener) = TcpListener::bind(&addr).await else {
            return;
        };

        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                continue;
            };
            let tx_c = tx.clone();
            let batch_tx_c = batch_tx.clone();
            let enabled_c = enabled_flag.clone();
            let settings_c = settings_shared.clone();
            tokio::spawn(async move {
                let Ok(Some(raw)) = tokio::time::timeout(
                    std::time::Duration::from_secs(5),
                    read_full_http_request(&mut socket),
                )
                .await
                else {
                    return;
                };
                let first_line = raw.lines().next().unwrap_or("");
                let origin = extract_origin_header(&raw);
                if !is_allowed_origin(origin) {
                    let body = r#"{"ok":false,"error":"forbidden"}"#;
                    let resp = format!(
                        "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                let cors_headers = match origin {
                    Some(o) => format!(
                        "Access-Control-Allow-Origin: {o}\r\nVary: Origin\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n"
                    ),
                    None => "Access-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n".to_string(),
                };

                if first_line.starts_with("OPTIONS ") {
                    let resp = format!("HTTP/1.1 204 No Content\r\n{cors_headers}Content-Length: 0\r\n\r\n");
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if first_line.starts_with("GET /ping") {
                    let enabled = enabled_c.load(Ordering::Relaxed);
                    let body = serde_json::json!({
                        "app": "Velocity",
                        "version": crate::updater::BUILD_VERSION,
                        "enabled": enabled
                    })
                    .to_string();
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if first_line.starts_with("GET /config") {
                    let body = {
                        let s = settings_c.lock().unwrap();
                        let exts: Vec<&str> = s
                            .file_types
                            .capture_extensions
                            .split_whitespace()
                            .collect();
                        let excl: Vec<&str> = s
                            .file_types
                            .excluded_sites
                            .split_whitespace()
                            .collect();
                        serde_json::json!({
                            "enabled": enabled_c.load(Ordering::Relaxed),
                            "ctx_download": s.general.ctx_menu_download,
                            "ctx_download_all": s.general.ctx_menu_download_all,
                            "panel_enabled": s.general.panel_enabled,
                            "panel_min_kb": s.general.panel_min_kb,
                            "capture_extensions": exts,
                            "excluded_sites": excl
                        })
                        .to_string()
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if first_line.starts_with("POST /capture-batch") && enabled_c.load(Ordering::Relaxed) {
                    if let Some(body_start) = raw.find("\r\n\r\n") {
                        let json_str = &raw[body_start + 4..];
                        if let Ok(payload) = serde_json::from_str::<BatchCapturePayload>(json_str.trim()) {
                            let valid_links: Vec<BatchLinkItem> = {
                                let s = settings_c.lock().unwrap();
                                payload
                                    .links
                                    .into_iter()
                                    .filter_map(|mut item| {
                                        let u = item.url.trim().to_string();
                                        if (u.starts_with("http://") || u.starts_with("https://"))
                                            && !s.is_url_excluded(&u)
                                        {
                                            item.url = u;
                                            Some(item)
                                        } else {
                                            None
                                        }
                                    })
                                    .collect()
                            };

                            if !valid_links.is_empty() {
                                let count = valid_links.len();
                                let _ = batch_tx_c.send(BatchCaptureRequest {
                                    referer: payload.referrer.or(payload.referer),
                                    user_agent: payload.user_agent,
                                    cookies: payload.cookies,
                                    links: valid_links,
                                });
                                let body = serde_json::json!({ "ok": true, "count": count }).to_string();
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
                                    body.len()
                                );
                                let _ = socket.write_all(resp.as_bytes()).await;
                                return;
                            }
                        }
                    }
                    let body = r#"{"ok":false,"error":"invalid batch payload"}"#;
                    let resp = format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if first_line.starts_with("POST /capture") && enabled_c.load(Ordering::Relaxed) {
                    if let Some(body_start) = raw.find("\r\n\r\n") {
                        let json_str = &raw[body_start + 4..];
                        if let Ok(payload) = serde_json::from_str::<BrowserCapturePayload>(json_str.trim()) {
                            let url = payload.url.trim().to_string();
                            let excluded = settings_c.lock().unwrap().is_url_excluded(&url);
                            if (url.starts_with("http://") || url.starts_with("https://")) && !excluded {
                                let _ = tx_c.send(CaptureRequest {
                                    url,
                                    filename: payload.filename,
                                    referer: payload.referrer.or(payload.referer),
                                    user_agent: payload.user_agent,
                                    cookies: payload.cookies,
                                    yt_watch_url: payload.yt_watch_url,
                                    yt_height: payload.yt_height,
                                    yt_audio_only: payload.yt_audio_only,
                                    yt_itag: payload.yt_itag,
                                    content_length: payload.content_length,
                                });
                                let body = r#"{"ok":true}"#;
                                let resp = format!(
                                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
                                    body.len()
                                );
                                let _ = socket.write_all(resp.as_bytes()).await;
                                return;
                            }
                        }
                    }
                    let body = r#"{"ok":false,"error":"invalid payload"}"#;
                    let resp = format!(
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                let resp = format!("HTTP/1.1 404 Not Found\r\n{cors_headers}Content-Length: 0\r\n\r\n");
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });
}

pub fn spawn_clipboard_watcher(
    settings_shared: Arc<Mutex<AppSettings>>,
    tx: mpsc::UnboundedSender<CaptureRequest>,
) {
    std::thread::spawn(move || {
        let mut last_seen = String::new();
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(initial) = clipboard.get_text() {
            last_seen = initial.trim().to_string();
        }

        loop {
            std::thread::sleep(std::time::Duration::from_millis(750));
            let (enabled, matches_fn) = {
                let s = settings_shared.lock().unwrap();
                (s.general.auto_clipboard_download, s.clone())
            };
            if !enabled {
                continue;
            }
            let Ok(text) = clipboard.get_text() else {
                continue;
            };
            let trimmed = text.trim().to_string();
            if trimmed == last_seen || trimmed.is_empty() {
                continue;
            }
            last_seen = trimmed.clone();
            if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                && !trimmed.contains('\n')
                && !trimmed.contains(' ')
                && matches_fn.matches_capture_extension(&trimmed)
            {
                let _ = tx.send(CaptureRequest {
                    url: trimmed,
                    filename: None,
                    referer: None,
                    user_agent: None,
                    cookies: None,
                    yt_watch_url: None,
                    yt_height: None,
                    yt_audio_only: false,
                    yt_itag: None,
                    content_length: None,
                });
            }
        }
    });
}

pub fn read_clipboard_url() -> Option<String> {
    let mut cb = arboard::Clipboard::new().ok()?;
    let txt = cb.get_text().ok()?;
    let t = txt.trim();
    if (t.starts_with("http://") || t.starts_with("https://")) && !t.contains('\n') {
        Some(t.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_capture_payload_with_cookies_and_headers() {
        let json = r#"{
            "url": "https://drive.example.com/file.zip",
            "filename": "file.zip",
            "referrer": "https://drive.example.com/",
            "user_agent": "Mozilla/5.0 Test",
            "cookies": "SID=abc123; HSID=xyz789"
        }"#;
        let p: BrowserCapturePayload = serde_json::from_str(json).unwrap();
        assert_eq!(p.url, "https://drive.example.com/file.zip");
        assert_eq!(p.referrer.as_deref(), Some("https://drive.example.com/"));
        assert_eq!(p.user_agent.as_deref(), Some("Mozilla/5.0 Test"));
        assert_eq!(p.cookies.as_deref(), Some("SID=abc123; HSID=xyz789"));
    }

    #[test]
    fn test_batch_capture_payload_deserialization() {
        let json = r#"{
            "referrer": "https://example.com/files",
            "user_agent": "Mozilla/5.0 Test",
            "cookies": "token=secret",
            "links": [
                {"url": "https://example.com/a.zip", "text": "Part 1"},
                {"url": "https://example.com/b.mp4", "text": null}
            ]
        }"#;
        let p: BatchCapturePayload = serde_json::from_str(json).unwrap();
        assert_eq!(p.links.len(), 2);
        assert_eq!(p.links[0].text.as_deref(), Some("Part 1"));
        assert_eq!(p.cookies.as_deref(), Some("token=secret"));
    }

    #[test]
    fn test_youtube_capture_payload_deserialization() {
        let json = r#"{
            "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "filename": "Sample Video [1080p].mp4",
            "referrer": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "yt_watch_url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "yt_height": 1080,
            "yt_audio_only": false,
            "yt_itag": 137,
            "content_length": 88290099
        }"#;
        let p: BrowserCapturePayload = serde_json::from_str(json).unwrap();
        assert_eq!(p.yt_watch_url.as_deref(), Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert_eq!(p.yt_height, Some(1080));
        assert!(!p.yt_audio_only);
        assert_eq!(p.yt_itag, Some(137));
        assert_eq!(p.content_length, Some(88290099));
    }

    #[test]
    fn test_origin_extraction_and_allowlist() {
        let raw = "GET /ping HTTP/1.1\r\nHost: 127.0.0.1:17420\r\nOrigin: chrome-extension://abcdef\r\n\r\n";
        assert_eq!(extract_origin_header(raw), Some("chrome-extension://abcdef"));
        assert!(is_allowed_origin(None));
        assert!(is_allowed_origin(Some("chrome-extension://abcdef")));
        assert!(is_allowed_origin(Some("edge-extension://12345")));
        assert!(is_allowed_origin(Some("moz-extension://xyz")));
        assert!(is_allowed_origin(Some("http://127.0.0.1:17420")));
        assert!(is_allowed_origin(Some("http://localhost:3000")));
        assert!(!is_allowed_origin(Some("https://evil.example")));
        assert!(!is_allowed_origin(Some("http://evil.example")));
        assert!(!is_allowed_origin(Some("chrome-extension://abc\r\nX-Injected: 1")));
    }
}
