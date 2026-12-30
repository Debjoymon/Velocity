use crate::model::AppSettings;
use futures_util::StreamExt;
use serde::Deserialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub const BUILD_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const BUILD_SHA: &str = env!("VELOCITY_BUILD_SHA");
pub const BUILD_DATE: &str = env!("VELOCITY_BUILD_DATE");

#[derive(Debug, Clone)]
pub struct ReleaseCheckResult {
    pub tag_name: String,
    pub asset_id: u64,
    pub asset_name: String,
    pub asset_size: u64,
    pub download_url: String,
    pub api_asset_url: String,
    pub remote_sha256: Option<String>,
    pub local_sha256: String,
    pub updated_at: String,
    pub update_available: bool,
}

#[derive(Debug, Clone)]
pub enum UpdateEvent {
    CheckDone {
        silent: bool,
        result: Result<ReleaseCheckResult, String>,
    },
    DownloadProgress {
        downloaded: u64,
        total: u64,
    },
    InstallReady(Result<PathBuf, String>),
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    id: u64,
    name: String,
    size: u64,
    url: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    updated_at: String,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

// ---------- Pure-Rust SHA-256 (FIPS 180-4 / RFC 6234) ----------
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    bit_len: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            bit_len: 0,
            buf: [0u8; 64],
            buf_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.bit_len = self.bit_len.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.bit_len;
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        let pad_len = if self.buf_len < 56 {
            56 - self.buf_len
        } else {
            120 - self.buf_len
        };
        let total = pad_len + 8;
        pad[pad_len..total].copy_from_slice(&bit_len.to_be_bytes());
        self.update(&pad[..total]);
        let mut out = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("Cannot open file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 65_536];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

pub fn is_valid_pe_exe(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == b'M' && bytes[1] == b'Z'
}

pub fn is_update_newer(
    local_sha: &str,
    local_size: u64,
    remote_sha: Option<&str>,
    remote_size: u64,
) -> bool {
    if let Some(r) = remote_sha {
        let cleaned = r.trim().strip_prefix("sha256:").unwrap_or(r.trim());
        if !cleaned.is_empty() {
            return !cleaned.eq_ignore_ascii_case(local_sha.trim());
        }
    }
    remote_size > 0 && remote_size != local_size
}

pub fn resolve_token(configured: &str) -> Option<String> {
    let c = configured.trim();
    if !c.is_empty() {
        return Some(c.to_string());
    }
    for key in ["VELOCITY_GH_TOKEN", "GH_TOKEN", "GITHUB_TOKEN"] {
        if let Ok(v) = std::env::var(key) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

pub async fn check_github_update(
    repo: String,
    configured_token: String,
    settings: AppSettings,
) -> Result<ReleaseCheckResult, String> {
    let repo = repo.trim().trim_matches('/').to_string();
    if !repo.contains('/') {
        return Err("Invalid repository format (expected owner/repo).".to_string());
    }
    let client = crate::engine::build_client(&settings)?;
    let token = resolve_token(&configured_token);

    let urls = [
        format!("https://api.github.com/repos/{repo}/releases/latest"),
        format!("https://api.github.com/repos/{repo}/releases/tags/v1.0.0"),
    ];

    let mut chosen: Option<GhRelease> = None;
    let mut last_status = 0u16;
    for url in urls {
        let mut req = client
            .get(&url)
            .header("User-Agent", "Velocity-Updater/1.0")
            .header("Accept", "application/vnd.github+json");
        if let Some(ref tok) = token {
            req = req.header("Authorization", format!("Bearer {tok}"));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| format!("Network error contacting GitHub: {e}"))?;
        last_status = resp.status().as_u16();
        if resp.status().is_success() {
            let body = resp
                .text()
                .await
                .map_err(|e| format!("Failed reading GitHub release response: {e}"))?;
            let rel: GhRelease = serde_json::from_str(&body)
                .map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;
            chosen = Some(rel);
            break;
        }
        if last_status == 401 || last_status == 403 {
            break;
        }
    }

    let rel = match chosen {
        Some(r) => r,
        None => {
            if matches!(last_status, 401 | 403 | 404) && token.is_none() {
                return Err(format!(
                    "Private repository or access denied (HTTP {last_status}). Enter a read-only GitHub Token below (saved locally on this PC) or open GitHub Releases."
                ));
            }
            return Err(format!("Could not fetch release metadata (HTTP {last_status})."));
        }
    };

    let asset = rel
        .assets
        .into_iter()
        .find(|a| a.name.eq_ignore_ascii_case("Velocity.exe"))
        .ok_or_else(|| "Velocity.exe asset not found in GitHub release.".to_string())?;

    let cur_exe = std::env::current_exe().map_err(|e| format!("Cannot locate current exe: {e}"))?;
    let local_size = std::fs::metadata(&cur_exe).map(|m| m.len()).unwrap_or(0);
    let local_sha = sha256_file(&cur_exe).unwrap_or_default();
    let remote_sha = asset
        .digest
        .as_deref()
        .map(|d| d.trim().strip_prefix("sha256:").unwrap_or(d.trim()).to_string())
        .filter(|s| !s.is_empty());
    let update_available = is_update_newer(&local_sha, local_size, remote_sha.as_deref(), asset.size);

    Ok(ReleaseCheckResult {
        tag_name: rel.tag_name,
        asset_id: asset.id,
        asset_name: asset.name,
        asset_size: asset.size,
        download_url: asset.browser_download_url,
        api_asset_url: asset.url,
        remote_sha256: remote_sha,
        local_sha256: local_sha,
        updated_at: asset.updated_at,
        update_available,
    })
}

pub async fn download_and_stage_update(
    info: ReleaseCheckResult,
    configured_token: String,
    settings: AppSettings,
    tx: mpsc::UnboundedSender<UpdateEvent>,
) -> Result<PathBuf, String> {
    let cur_exe = std::env::current_exe().map_err(|e| format!("Cannot locate current exe: {e}"))?;
    let exe_dir = cur_exe
        .parent()
        .ok_or_else(|| "Cannot determine executable folder.".to_string())?;
    let new_path = exe_dir.join("Velocity.exe.new");

    let client = crate::engine::build_client(&settings)?;
    let token = resolve_token(&configured_token);

    let mut req = if let Some(ref tok) = token {
        client
            .get(&info.api_asset_url)
            .header("User-Agent", "Velocity-Updater/1.0")
            .header("Accept", "application/octet-stream")
            .header("Authorization", format!("Bearer {tok}"))
    } else {
        client
            .get(&info.download_url)
            .header("User-Agent", "Velocity-Updater/1.0")
    };
    let _ = &mut req;

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed downloading update: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Update download failed (HTTP {})", resp.status().as_u16()));
    }

    let total = resp.content_length().unwrap_or(info.asset_size);
    let mut file = std::fs::File::create(&new_path)
        .map_err(|e| format!("Cannot write update file in app folder: {e}"))?;
    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;
    let mut header_bytes = [0u8; 2];
    let mut header_len = 0usize;
    let mut last_emit = Instant::now();

    while let Some(chunk_res) = stream.next().await {
        let chunk = chunk_res.map_err(|e| {
            let _ = std::fs::remove_file(&new_path);
            format!("Update stream error: {e}")
        })?;
        if header_len < 2 {
            let take = (2 - header_len).min(chunk.len());
            header_bytes[header_len..header_len + take].copy_from_slice(&chunk[..take]);
            header_len += take;
        }
        file.write_all(&chunk).map_err(|e| {
            let _ = std::fs::remove_file(&new_path);
            format!("Update disk write error: {e}")
        })?;
        downloaded += chunk.len() as u64;
        if last_emit.elapsed() >= Duration::from_millis(80) {
            let _ = tx.send(UpdateEvent::DownloadProgress { downloaded, total });
            last_emit = Instant::now();
        }
    }
    let _ = file.flush();
    drop(file);
    let _ = tx.send(UpdateEvent::DownloadProgress { downloaded, total });

    if downloaded < 500_000 || !is_valid_pe_exe(&header_bytes[..header_len]) {
        let _ = std::fs::remove_file(&new_path);
        return Err("Downloaded file is not a valid Windows executable.".to_string());
    }

    if let Some(ref expected) = info.remote_sha256 {
        let actual = sha256_file(&new_path)?;
        if !actual.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&new_path);
            return Err("SHA-256 verification failed! Update aborted for safety.".to_string());
        }
    }

    Ok(new_path)
}

pub fn build_update_cmd_script(cur: &str, new_exe: &str, bak: &str, pid: u32) -> String {
    let cur_s = cur.replace('%', "%%");
    let new_s = new_exe.replace('%', "%%");
    let bak_s = bak.replace('%', "%%");

    format!(
        "@echo off\r\n\
         chcp 65001 >nul\r\n\
         set \"CUR={cur_s}\"\r\n\
         set \"NEW={new_s}\"\r\n\
         set \"BAK={bak_s}\"\r\n\
         for /L %%i in (1,1,40) do (\r\n\
           tasklist /FI \"PID eq {pid}\" /NH 2>nul | find \"{pid}\" >nul\r\n\
           if errorlevel 1 goto apply\r\n\
           timeout /t 1 /nobreak >nul\r\n\
         )\r\n\
         :apply\r\n\
         if exist \"%BAK%\" del /f /q \"%BAK%\" >nul 2>&1\r\n\
         move /y \"%CUR%\" \"%BAK%\" >nul 2>&1\r\n\
         if errorlevel 1 goto relaunch\r\n\
         move /y \"%NEW%\" \"%CUR%\" >nul 2>&1\r\n\
         if errorlevel 1 (\r\n\
           move /y \"%BAK%\" \"%CUR%\" >nul 2>&1\r\n\
           goto relaunch\r\n\
         )\r\n\
         del /f /q \"%BAK%\" >nul 2>&1\r\n\
         :relaunch\r\n\
         start \"\" \"%CUR%\"\r\n\
         del /f /q \"%~f0\" >nul 2>&1\r\n"
    )
}

#[cfg(windows)]
pub fn spawn_self_replace_and_relaunch(new_exe: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let cur_exe = std::env::current_exe().map_err(|e| format!("Cannot locate current exe: {e}"))?;
    let bak_exe = cur_exe.with_extension("exe.bak");
    let pid = std::process::id();
    let script_path = std::env::temp_dir().join("velocity_apply_update.cmd");

    let script = build_update_cmd_script(
        &cur_exe.to_string_lossy(),
        &new_exe.to_string_lossy(),
        &bak_exe.to_string_lossy(),
        pid,
    );

    std::fs::write(&script_path, script)
        .map_err(|e| format!("Failed writing update helper script: {e}"))?;
    std::process::Command::new("cmd.exe")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed launching update helper: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn spawn_self_replace_and_relaunch(_new_exe: &Path) -> Result<(), String> {
    Err("Self-update is only supported on Windows.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_known_vectors() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn test_is_update_newer_and_pe_check() {
        assert!(!is_update_newer("abcdef", 100, Some("sha256:ABCDEF"), 200));
        assert!(is_update_newer("abcdef", 100, Some("sha256:123456"), 100));
        assert!(is_update_newer("abcdef", 100, None, 200));
        assert!(!is_update_newer("abcdef", 100, None, 100));
        assert!(is_valid_pe_exe(b"MZ\x90\x00"));
        assert!(!is_valid_pe_exe(b"<!DOCTYPE html>"));
        assert!(!is_valid_pe_exe(b"M"));
    }

    #[test]
    fn test_build_update_cmd_script() {
        let s = build_update_cmd_script(
            r"C:\Apps\100% বাংলা\Velocity.exe",
            r"C:\Apps\100% বাংলা\Velocity.exe.new",
            r"C:\Apps\100% বাংলা\Velocity.exe.bak",
            4321,
        );
        assert!(s.contains("chcp 65001 >nul"));
        assert!(s.contains(r"C:\Apps\100%% বাংলা\Velocity.exe"));
        assert!(s.contains("tasklist /FI \"PID eq 4321\" /NH"));
    }
}
