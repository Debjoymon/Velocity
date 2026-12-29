use crate::model::AppSettings;
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub struct CaptureRequest {
    pub url: String,
    pub filename: Option<String>,
    pub referer: Option<String>,
    pub user_agent: Option<String>,
    pub cookies: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BrowserCapturePayload {
    url: String,
    filename: Option<String>,
    referrer: Option<String>,
    referer: Option<String>,
    user_agent: Option<String>,
    cookies: Option<String>,
}

pub fn spawn_capture_bridge(
    runtime: tokio::runtime::Handle,
    port: u16,
    enabled_flag: Arc<AtomicBool>,
    settings_shared: Arc<Mutex<AppSettings>>,
    tx: mpsc::UnboundedSender<CaptureRequest>,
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
            let enabled_c = enabled_flag.clone();
            let settings_c = settings_shared.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 65536];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let raw = String::from_utf8_lossy(&buf[..n]);
                let mut lines = raw.lines();
                let first_line = lines.next().unwrap_or("");

                let cors_headers = "Access-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n";

                if first_line.starts_with("OPTIONS ") {
                    let resp = format!("HTTP/1.1 204 No Content\r\n{cors_headers}Content-Length: 0\r\n\r\n");
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if first_line.starts_with("GET /ping") {
                    let body = if enabled_c.load(Ordering::Relaxed) {
                        r#"{"app":"Velocity","version":"1.0.0","enabled":true}"#
                    } else {
                        r#"{"app":"Velocity","version":"1.0.0","enabled":false}"#
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    return;
                }

                if first_line.starts_with("GET /config") {
                    let (ctx_dl, ctx_all, panel_en, min_kb) = {
                        let s = settings_c.lock().unwrap();
                        (
                            s.general.ctx_menu_download,
                            s.general.ctx_menu_download_all,
                            s.general.panel_enabled,
                            s.general.panel_min_kb,
                        )
                    };
                    let body = format!(
                        r#"{{"ctx_download":{ctx_dl},"ctx_download_all":{ctx_all},"panel_enabled":{panel_en},"panel_min_kb":{min_kb}}}"#
                    );
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{cors_headers}Content-Length: {}\r\n\r\n{body}",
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
        // Seed initial clipboard so we don't pop up immediately on launch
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
