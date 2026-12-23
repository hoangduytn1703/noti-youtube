//! Linux stand-in for src/win.rs (DPAPI, registry, shell): same functions, no Windows.
//! Secrets are only base64-wrapped here: this build is for testing on a dev machine.
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
pub fn protect(secret: &str) -> Result<String, String> {
    Ok(format!("dpapi:{}", STANDARD.encode(secret)))
}
pub fn unprotect(stored: &str) -> Result<String, String> {
    match stored.strip_prefix("dpapi:") {
        Some(b64) => String::from_utf8(STANDARD.decode(b64).map_err(|_| "Không giải mã được token.".to_string())?)
            .map_err(|_| "Không giải mã được token.".to_string()),
        None => Ok(stored.to_string()),
    }
}
pub fn autostart_enabled() -> bool {
    false
}
pub fn set_autostart(_enable: bool) -> Result<(), String> {
    Err("Bản thử trên Linux không có tự chạy khi bật máy.".into())
}
pub fn open_url(_url: &str) {}
pub fn message_box(title: &str, text: &str) {
    eprintln!("[{title}] {text}");
}
pub fn spawn_detached(_exe: &std::path::Path, _args: &str) -> Result<(), String> {
    Err("Bản thử trên Linux không tự cập nhật.".into())
}
pub fn set_main_thread() {}
pub fn request_quit() {}
pub fn local_time_string() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) + 7 * 3600;
    format!("{:02}:{:02}:{:02}", secs / 3600 % 24, secs / 60 % 60, secs % 60)
}
