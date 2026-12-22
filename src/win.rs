//! Small Windows API wrappers: DPAPI, autostart registry value, opening URLs, message boxes, local time.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONWARNING, MB_OK, MessageBoxW, SW_SHOWNORMAL};

const PROTECTED_PREFIX: &str = "dpapi:";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "NotiYouTube";

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
}

/// Encrypt a secret for the current Windows user (DPAPI).
pub fn protect(secret: &str) -> Result<String, String> {
    let input = blob(secret.as_bytes());
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    // SAFETY: input points to live bytes; output is allocated by the API and freed with LocalFree.
    let ok = unsafe {
        CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
    };
    if ok == 0 {
        return Err("Windows không mã hoá được token (DPAPI).".into());
    }
    let bytes = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(output.pbData as _) };
    Ok(format!("{PROTECTED_PREFIX}{}", B64.encode(bytes)))
}

/// Decrypt a value made by `protect`. Plain values (hand-edited files) are returned as-is.
pub fn unprotect(stored: &str) -> Result<String, String> {
    let Some(encoded) = stored.strip_prefix(PROTECTED_PREFIX) else { return Ok(stored.to_string()) };
    let bytes = B64.decode(encoded).map_err(|_| "Token đã lưu bị hỏng.".to_string())?;
    let input = blob(&bytes);
    let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
    // SAFETY: as in `protect`.
    let ok = unsafe {
        CryptUnprotectData(&input, null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut output)
    };
    if ok == 0 {
        return Err("Không giải mã được token (dữ liệu được tạo bởi tài khoản Windows khác?). Nhập lại token.".into());
    }
    let plain = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(output.pbData as _) };
    String::from_utf8(plain).map_err(|_| "Token đã lưu bị hỏng.".to_string())
}

fn open_run_key(access: u32) -> Option<HKEY> {
    let mut key: HKEY = null_mut();
    let path = wide(RUN_KEY);
    // SAFETY: valid null-terminated path; key is closed by the caller.
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key) };
    (rc == ERROR_SUCCESS).then_some(key)
}

fn autostart_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Không tìm được đường dẫn chương trình: {e}"))?;
    Ok(format!("\"{}\" --background", exe.display()))
}

/// True when the Run value exists and points at this exe.
pub fn autostart_enabled() -> bool {
    let Some(key) = open_run_key(KEY_QUERY_VALUE) else { return false };
    let name = wide(RUN_VALUE);
    let mut buf = vec![0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffer and size describe the same allocation.
    let rc = unsafe {
        RegQueryValueExW(key, name.as_ptr(), null(), null_mut(), buf.as_mut_ptr() as *mut u8, &mut size)
    };
    unsafe { RegCloseKey(key) };
    if rc != ERROR_SUCCESS {
        return false;
    }
    let len = (size as usize / 2).min(buf.len());
    let value = String::from_utf16_lossy(&buf[..len]).trim_end_matches('\0').to_string();
    autostart_command().map(|cmd| value.eq_ignore_ascii_case(&cmd)).unwrap_or(false)
}

pub fn set_autostart(enable: bool) -> Result<(), String> {
    let key = open_run_key(KEY_SET_VALUE).ok_or("Không mở được mục tự chạy trong registry.")?;
    let name = wide(RUN_VALUE);
    let rc = if enable {
        let data = wide(&autostart_command()?);
        // SAFETY: data is a null-terminated UTF-16 string; size in bytes includes the terminator.
        unsafe { RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32) }
    } else {
        let rc = unsafe { RegDeleteValueW(key, name.as_ptr()) };
        if rc == windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND { ERROR_SUCCESS } else { rc }
    };
    unsafe { RegCloseKey(key) };
    if rc == ERROR_SUCCESS { Ok(()) } else { Err(format!("Không ghi được registry (mã lỗi {rc}).")) }
}

pub fn open_url(url: &str) {
    let verb = wide("open");
    let target = wide(url);
    // SAFETY: null-terminated strings that live for the call.
    unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), target.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

pub fn message_box(title: &str, text: &str) {
    let (t, m) = (wide(title), wide(text));
    // SAFETY: null-terminated strings that live for the call.
    unsafe { MessageBoxW(null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONWARNING) };
}

/// Start a program WITHOUT handle inheritance. std::process::Command always lets the child
/// inherit inheritable handles, and tiny_http's cloned connection sockets are inheritable:
/// the restarted app would then keep the old browser connections open and the UI would hang.
pub fn spawn_detached(exe: &std::path::Path, args: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let app: Vec<u16> = exe.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut command_line = wide(&format!("\"{}\" {args}", exe.display())); // must be writable
    // SAFETY: zeroed STARTUPINFOW/PROCESS_INFORMATION are valid inputs; strings are null-terminated.
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessW(
            app.as_ptr(),
            command_line.as_mut_ptr(),
            null(),
            null(),
            0, // bInheritHandles = FALSE
            0,
            null(),
            null(),
            &si,
            &mut pi,
        );
        if ok == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    Ok(())
}

static MAIN_THREAD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Remember the thread that runs the message loop (the tray lives there).
pub fn set_main_thread() {
    // SAFETY: plain query of the calling thread id.
    let id = unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
    MAIN_THREAD.store(id, std::sync::atomic::Ordering::SeqCst);
}

/// Ask the message loop to end; main() then saves, removes the tray icon and exits.
pub fn request_quit() {
    let id = MAIN_THREAD.load(std::sync::atomic::Ordering::SeqCst);
    if id == 0 {
        std::process::exit(0);
    }
    // SAFETY: posting WM_QUIT to a thread id is harmless if the thread is gone.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
            id,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT,
            0,
            0,
        )
    };
}

pub fn local_time_string() -> String {
    // SAFETY: GetLocalTime only writes the struct.
    let t = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    format!("{:02}/{:02}/{} {:02}:{:02}:{:02}", t.wDay, t.wMonth, t.wYear, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After an update the new process is started while browser connections are still open.
    /// If it inherited those sockets, they would never close and the UI would hang.
    #[test]
    fn spawned_process_does_not_keep_our_sockets_open() {
        use std::io::Read;
        use std::net::{TcpListener, TcpStream};
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (server_side, _) = listener.accept().unwrap();
        let server_clone = server_side.try_clone().unwrap(); // tiny_http keeps a cloned read/write pair
        // A child that lives about 3 seconds.
        let cmd = std::path::Path::new(r"C:\Windows\System32\cmd.exe");
        spawn_detached(cmd, "/c ping -n 4 127.0.0.1 >nul").unwrap();
        drop(server_clone);
        drop(server_side);
        drop(listener);
        client.set_read_timeout(Some(std::time::Duration::from_millis(1500))).unwrap();
        let mut buf = [0u8; 1];
        let read = client.read(&mut buf);
        assert!(matches!(read, Ok(0)), "our side closed, so the client must see EOF at once; got {read:?}");
    }

    #[test]
    fn dpapi_round_trip() {
        let secret = "1234567890:abcDEF_token-value";
        let stored = protect(secret).unwrap();
        assert!(stored.starts_with(PROTECTED_PREFIX));
        assert!(!stored.contains(secret));
        assert_eq!(unprotect(&stored).unwrap(), secret);
        assert_eq!(unprotect("plain-token").unwrap(), "plain-token");
        assert!(unprotect("dpapi:not-base64!!").is_err());
    }
}
