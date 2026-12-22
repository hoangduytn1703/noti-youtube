//! Self-update from GitHub Releases: find the latest release, download `NotiYouTube.exe`,
//! verify it against `NotiYouTube.exe.sha256` from the same release, swap the file in place
//! (a running exe can be renamed on Windows, not overwritten) and restart.

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/hoangduytn1703/noti-youtube/releases/latest";
pub const EXE_ASSET: &str = "NotiYouTube.exe";
pub const SHA_ASSET: &str = "NotiYouTube.exe.sha256";
pub const MAX_EXE_BYTES: u64 = 60 * 1024 * 1024;
const NOTES_LIMIT: usize = 1500;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page_url: String,
    #[serde(skip)]
    pub exe_url: Option<String>,
    #[serde(skip)]
    pub sha_url: Option<String>,
}

/// Where to look for releases. NOTIYT_UPDATE_URL points at a test server (http allowed on its host).
pub struct Source {
    pub api_url: String,
    pub dev_host: Option<String>,
}

impl Source {
    pub fn from_env() -> Self {
        match std::env::var("NOTIYT_UPDATE_URL").ok().filter(|u| !u.is_empty()) {
            Some(url) => {
                let host = host_of(&url).map(str::to_string);
                Self { api_url: url, dev_host: host }
            }
            None => Self { api_url: LATEST_RELEASE_API.to_string(), dev_host: None },
        }
    }

    /// Release files may only come from GitHub over HTTPS (or the test server).
    pub fn allows_download(&self, url: &str) -> bool {
        let Some(host) = host_of(url) else { return false };
        if let Some(dev) = &self.dev_host {
            if host == dev {
                return true;
            }
        }
        url.starts_with("https://") && (host == "github.com" || host.ends_with(".githubusercontent.com"))
    }
}

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then_some(host)
}

/// "v1.2.3" / "1.2" -> (1, 2, 3) / (1, 2, 0). Pre-release suffixes are ignored.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let num = |i: usize| parts.get(i).map_or(Some(0), |p| p.parse::<u64>().ok());
    Some((num(0)?, num(1)?, num(2)?))
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parse_version(candidate), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// Read the GitHub "latest release" JSON.
pub fn parse_release(json: &Value) -> Result<Release, String> {
    let tag = json.get("tag_name").and_then(Value::as_str).ok_or("GitHub không trả về phiên bản.")?;
    let (a, b, c) = parse_version(tag).ok_or_else(|| format!("Phiên bản \"{tag}\" trên GitHub không hợp lệ."))?;
    let asset_url = |name: &str| {
        json.get("assets")?
            .as_array()?
            .iter()
            .find(|x| x.get("name").and_then(Value::as_str) == Some(name))?
            .get("browser_download_url")?
            .as_str()
            .map(str::to_string)
    };
    let notes: String = json.get("body").and_then(Value::as_str).unwrap_or("").chars().take(NOTES_LIMIT).collect();
    Ok(Release {
        version: format!("{a}.{b}.{c}"),
        notes,
        page_url: json.get("html_url").and_then(Value::as_str).unwrap_or("").to_string(),
        exe_url: asset_url(EXE_ASSET),
        sha_url: asset_url(SHA_ASSET),
    })
}

/// First token of a `sha256sum`-style line, if it is a SHA-256 hex digest.
pub fn parse_sha_file(text: &str) -> Option<String> {
    let token = text.split_whitespace().next()?.trim_start_matches('\u{feff}').to_ascii_lowercase();
    (token.len() == 64 && token.chars().all(|c| c.is_ascii_hexdigit())).then_some(token)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Check a downloaded exe before it replaces the running one.
pub fn verify_exe(bytes: &[u8], sha_file: &str) -> Result<(), String> {
    let expected = parse_sha_file(sha_file).ok_or("File kiểm tra (.sha256) của bản mới không hợp lệ.")?;
    if bytes.len() < 1024 || !bytes.starts_with(b"MZ") {
        return Err("File tải về không phải chương trình Windows.".into());
    }
    if sha256_hex(bytes) != expected {
        return Err("File tải về không khớp mã kiểm tra (SHA256), đã huỷ cập nhật.".into());
    }
    Ok(())
}

fn sibling(exe: &Path, suffix: &str) -> PathBuf {
    let stem = exe.file_stem().and_then(|s| s.to_str()).unwrap_or("NotiYouTube");
    exe.with_file_name(format!("{stem}.{suffix}.exe"))
}

/// The previous exe kept after an update (deleted on the next start).
pub fn old_exe_path(exe: &Path) -> PathBuf {
    sibling(exe, "old")
}

/// Put `bytes` in place of the running exe. Returns the exe path to start.
pub fn swap_exe(exe: &Path, bytes: &[u8]) -> Result<(), String> {
    let new_path = sibling(exe, "new");
    let old_path = old_exe_path(exe);
    let dir = exe.parent().map(|d| d.display().to_string()).unwrap_or_default();
    std::fs::write(&new_path, bytes).map_err(|e| {
        format!("Không ghi được bản mới vào thư mục {dir} ({e}). Hãy để tool trong thư mục bạn có quyền ghi (vd Documents) hoặc tải bản mới thủ công.")
    })?;
    let _ = std::fs::remove_file(&old_path);
    if let Err(e) = std::fs::rename(exe, &old_path) {
        let _ = std::fs::remove_file(&new_path);
        return Err(format!("Không đổi tên được file tool đang chạy ({e})."));
    }
    if let Err(e) = std::fs::rename(&new_path, exe) {
        let _ = std::fs::rename(&old_path, exe); // put the running version back
        let _ = std::fs::remove_file(&new_path);
        return Err(format!("Không đặt được bản mới vào chỗ cũ ({e})."));
    }
    Ok(())
}

/// Undo `swap_exe` (used when the new exe cannot be started).
pub fn rollback(exe: &Path) {
    let old_path = old_exe_path(exe);
    if old_path.exists() {
        let _ = std::fs::remove_file(exe);
        let _ = std::fs::rename(&old_path, exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.10"), Some((1, 10, 0)));
        assert_eq!(parse_version("v2.0.0-beta.1"), Some((2, 0, 0)));
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert!(is_newer("v1.10.0", "1.9.9"));
        assert!(is_newer("1.1.0", "1.0.1"));
        assert!(!is_newer("1.1.0", "1.1.0"));
        assert!(!is_newer("1.0.9", "1.1.0"), "never downgrade");
        assert!(!is_newer("garbage", "1.0.0"));
    }

    #[test]
    fn reads_release_json() {
        let r = parse_release(&json!({
            "tag_name": "v1.2.0",
            "html_url": "https://github.com/x/y/releases/tag/v1.2.0",
            "body": "Sửa lỗi",
            "assets": [
                { "name": "NotiYouTube-1.2.0-windows-x64.zip", "browser_download_url": "https://github.com/z.zip" },
                { "name": "NotiYouTube.exe", "browser_download_url": "https://github.com/x/y/releases/download/v1.2.0/NotiYouTube.exe" },
                { "name": "NotiYouTube.exe.sha256", "browser_download_url": "https://github.com/x/y/releases/download/v1.2.0/NotiYouTube.exe.sha256" }
            ]
        }))
        .unwrap();
        assert_eq!(r.version, "1.2.0");
        assert_eq!(r.notes, "Sửa lỗi");
        assert!(r.exe_url.unwrap().ends_with("/NotiYouTube.exe"));
        assert!(r.sha_url.unwrap().ends_with(".sha256"));
        let no_assets = parse_release(&json!({ "tag_name": "v1.0.0" })).unwrap();
        assert!(no_assets.exe_url.is_none());
        assert!(parse_release(&json!({})).is_err());
    }

    #[test]
    fn downloads_only_from_github_https() {
        let s = Source { api_url: String::new(), dev_host: None };
        assert!(s.allows_download("https://github.com/x/y/releases/download/v1/NotiYouTube.exe"));
        assert!(s.allows_download("https://release-assets.githubusercontent.com/abc"));
        assert!(!s.allows_download("http://github.com/x"));
        assert!(!s.allows_download("https://github.com.evil.example/x"));
        assert!(!s.allows_download("https://evil.example/github.com/x"));
        let dev = Source { api_url: String::new(), dev_host: Some("127.0.0.1:47500".into()) };
        assert!(dev.allows_download("http://127.0.0.1:47500/NotiYouTube.exe"));
        assert!(!dev.allows_download("http://127.0.0.1:9999/NotiYouTube.exe"));
    }

    #[test]
    fn verifies_downloads() {
        let mut exe = b"MZ".to_vec();
        exe.resize(4096, 7);
        let good = format!("{}  NotiYouTube.exe\n", sha256_hex(&exe));
        assert!(verify_exe(&exe, &good).is_ok());
        assert!(verify_exe(&exe, &good.to_uppercase()).is_ok());
        let mut tampered = exe.clone();
        tampered[100] ^= 1;
        assert!(verify_exe(&tampered, &good).unwrap_err().contains("SHA256"));
        assert!(verify_exe(b"<html>not an exe</html>", &good).is_err());
        assert!(verify_exe(&exe, "not-a-hash").is_err());
    }

    #[test]
    fn swaps_and_rolls_back_files() {
        let dir = std::env::temp_dir().join(format!("notiyt-swap-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("NotiYouTube.exe");
        std::fs::write(&exe, b"old").unwrap();
        swap_exe(&exe, b"new").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(old_exe_path(&exe)).unwrap(), b"old");
        rollback(&exe);
        assert_eq!(std::fs::read(&exe).unwrap(), b"old");
        assert!(!old_exe_path(&exe).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
