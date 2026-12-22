//! Files in %APPDATA%\NotiYouTube: config.json, state.json, app.log.

use crate::model::{Config, State};
use crate::win;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const LOG_MAX_BYTES: u64 = 1024 * 1024;

static LOG: Mutex<Option<File>> = Mutex::new(None);

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn new(dir: PathBuf) -> std::io::Result<Self> {
        fs::create_dir_all(&dir)?;
        Ok(Self { dir })
    }

    /// %APPDATA%\NotiYouTube, or NOTIYT_DATA_DIR when set (development and tests).
    pub fn default_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("NOTIYT_DATA_DIR").filter(|d| !d.is_empty()) {
            return PathBuf::from(dir);
        }
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join("NotiYouTube")
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn config_path(&self) -> PathBuf {
        self.dir.join("config.json")
    }

    fn state_path(&self) -> PathBuf {
        self.dir.join("state.json")
    }

    /// A broken config.json stops the app: never silently drop the user's bots and channels.
    pub fn load_config(&self) -> Result<Config, String> {
        let path = self.config_path();
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str::<Config>(&text)
                .map(Config::sanitize)
                .map_err(|e| format!("File {} bị lỗi ({e}). Sửa hoặc xoá file đó rồi mở lại.", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("Không đọc được {}: {e}", path.display())),
        }
    }

    /// A broken state.json is set aside and started fresh (it only costs "seen" history).
    pub fn load_state(&self) -> State {
        let path = self.state_path();
        let Ok(text) = fs::read_to_string(&path) else { return State::default() };
        match serde_json::from_str::<State>(&text) {
            Ok(state) => state.sanitize(),
            Err(e) => {
                log(&format!("state.json bị lỗi ({e}), bắt đầu lại; bản cũ lưu ở state.bad.json"));
                let _ = fs::rename(&path, self.dir.join("state.bad.json"));
                State::default()
            }
        }
    }

    pub fn save(&self, config: &Config, state: &State) -> std::io::Result<()> {
        write_atomic(&self.config_path(), &serde_json::to_vec_pretty(config)?)?;
        write_atomic(&self.state_path(), &serde_json::to_vec_pretty(state)?)
    }

    pub fn init_log(&self) {
        let path = self.dir.join("app.log");
        if fs::metadata(&path).map(|m| m.len() > LOG_MAX_BYTES).unwrap_or(false) {
            let _ = fs::rename(&path, self.dir.join("app.old.log"));
        }
        if let Ok(file) = OpenOptions::new().create(true).append(true).open(path) {
            *LOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    match fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        // Windows: target briefly locked (antivirus, editor) -> write in place.
        Err(_) => fs::write(path, bytes),
    }
}

/// Append a line to app.log (and stderr in debug builds). Never pass secrets here.
pub fn log(msg: &str) {
    let line = format!("[{}] {msg}\n", win::local_time_string());
    if cfg!(debug_assertions) {
        eprint!("{line}");
    }
    if let Some(file) = LOG.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let _ = file.write_all(line.as_bytes());
    }
}
