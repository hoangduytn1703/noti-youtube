//! The app core: data in memory, the periodic check, and the operations the UI calls.

use crate::feed::{self, ChannelSpec, Diff, Feed, Video};
use crate::model::{
    Bot, Channel, ChannelMeta, Config, HISTORY_LIMIT, HISTORY_PAGE_MAX, HISTORY_PAGE_MIN, HistoryItem, INTERVAL_MAX,
    INTERVAL_MIN, LatestVideo, State,
};
use crate::net::{ChatInfo, Net};
use crate::store::{Store, log};
use crate::{update, win};
use serde::Serialize;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const MAX_LINES_PER_ADD: usize = 100;
const ADD_WORKERS: usize = 4;
const TEST_MESSAGE: &str = "✅ Noti YouTube đã kết nối. Khi kênh YouTube bạn theo dõi có video mới, bot sẽ báo ở đây.";

/// An error whose message is meant for the user (HTTP 400 in the API).
#[derive(Debug)]
pub struct UserError(pub String);

impl From<String> for UserError {
    fn from(s: String) -> Self {
        UserError(s)
    }
}

impl From<&str> for UserError {
    fn from(s: &str) -> Self {
        UserError(s.to_string())
    }
}

pub type Res<T> = Result<T, UserError>;

struct Data {
    config: Config,
    state: State,
}

#[derive(Default)]
struct Wake {
    reschedule: bool,
    quit: bool,
}

pub struct App {
    store: Store,
    net: Net,
    data: Mutex<Data>,
    check_lock: Mutex<()>,
    save_lock: Mutex<()>,
    checking: AtomicBool,
    wake: Mutex<Wake>,
    wake_cv: Condvar,
    next_run: Mutex<Option<SystemTime>>,
    started_at: String,
    update_source: update::Source,
    update: Mutex<UpdateState>,
    installing: AtomicBool,
}

#[derive(Default)]
struct UpdateState {
    latest: Option<update::Release>,
    checked_at: Option<String>,
    error: Option<String>,
}

/// What `PUT /api/settings` may change; a field left `None` keeps its value.
#[derive(Debug, Default)]
pub struct SettingsChange {
    pub interval_min: Option<u32>,
    pub skip_shorts: Option<bool>,
    pub autostart: Option<bool>,
    pub history_page_size: Option<u32>,
    pub hide_bots: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddResult {
    pub input: String,
    /// "added" | "exists" | "error"
    pub status: &'static str,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendResult {
    pub chat_id: String,
    pub ok: bool,
    pub error: Option<String>,
}

/// A bot as needed for sending, copied out of the lock.
struct Target {
    name: String,
    token: String,
    chat_ids: Vec<String>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_iso() -> String {
    iso(SystemTime::now())
}

fn iso(t: SystemTime) -> String {
    OffsetDateTime::from(t).format(&Rfc3339).unwrap_or_default()
}

fn new_id(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{prefix}{:x}{:x}", nanos, COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// Feed URL that bypasses YouTube's stale cache (unique per request).
fn latest_of(feed: &Feed) -> Option<LatestVideo> {
    feed.videos.first().map(|v: &Video| LatestVideo {
        id: v.id.clone(),
        title: v.title.clone(),
        url: v.url.clone(),
        published: v.published.clone(),
        is_short: v.is_short,
    })
}

/// Reject characters that would break the API URL path; Zalo checks the rest.
fn check_token_shape(token: &str) -> Res<()> {
    if token.is_empty() {
        return Err("Hãy nhập token của bot.".into());
    }
    if token.len() > 300 || token.chars().any(|c| c.is_whitespace() || c.is_control() || "/?#%\\".contains(c)) {
        return Err("Token không hợp lệ.".into());
    }
    Ok(())
}

fn clean_name(name: &str) -> String {
    name.trim().chars().filter(|c| !c.is_control()).take(60).collect()
}

impl App {
    pub fn load(store: Store) -> Result<Self, String> {
        let config = store.load_config()?;
        let state = store.load_state();
        Ok(Self {
            store,
            net: Net::new(),
            data: Mutex::new(Data { config, state }),
            check_lock: Mutex::new(()),
            save_lock: Mutex::new(()),
            checking: AtomicBool::new(false),
            wake: Mutex::new(Wake::default()),
            wake_cv: Condvar::new(),
            next_run: Mutex::new(None),
            started_at: now_iso(),
            update_source: update::Source::from_env(),
            update: Mutex::new(UpdateState::default()),
            installing: AtomicBool::new(false),
        })
    }

    pub fn store_dir(&self) -> String {
        self.store.dir().display().to_string()
    }

    /// Save config + state. The save lock is taken before copying, so the last write is the newest.
    pub fn persist(&self) {
        let _save = lock(&self.save_lock);
        let (config, state) = {
            let d = lock(&self.data);
            (d.config.clone(), d.state.clone())
        };
        if let Err(e) = self.store.save(&config, &state) {
            log(&format!("Không lưu được dữ liệu: {e}"));
        }
    }

    // ---------- periodic check ----------

    pub fn run_scheduler(&self) {
        loop {
            self.check_all();
            let last = SystemTime::now();
            loop {
                let interval = Duration::from_secs(u64::from(lock(&self.data).config.interval_min) * 60);
                let due = last + interval;
                *lock(&self.next_run) = Some(due);
                let mut wake = lock(&self.wake);
                if wake.quit {
                    return;
                }
                if wake.reschedule {
                    wake.reschedule = false;
                    continue;
                }
                let now = SystemTime::now();
                if now >= due {
                    break;
                }
                // Wake at least every 30 s and compare wall-clock time, so sleep/hibernate is handled.
                let wait = due.duration_since(now).unwrap_or_default().min(Duration::from_secs(30));
                drop(self.wake_cv.wait_timeout(wake, wait).unwrap_or_else(|e| e.into_inner()));
            }
        }
    }

    pub fn shutdown(&self) {
        lock(&self.wake).quit = true;
        self.wake_cv.notify_all();
        self.persist();
    }

    /// Check every enabled channel once. Concurrent callers wait for the running check, then run their own.
    pub fn check_all(&self) -> usize {
        let _running = lock(&self.check_lock);
        self.checking.store(true, Ordering::SeqCst);
        let channels: Vec<Channel> =
            lock(&self.data).config.channels.iter().filter(|c| c.enabled).cloned().collect();
        let mut sent = 0;
        for channel in channels {
            match self.check_channel(&channel) {
                Ok(n) => sent += n,
                Err(e) => {
                    log(&format!("Lỗi khi kiểm tra \"{}\": {e}", channel.name));
                    let mut d = lock(&self.data);
                    if d.config.channels.iter().any(|c| c.id == channel.id) {
                        let meta = d.state.meta.entry(channel.id.clone()).or_default();
                        meta.last_checked_at = Some(now_iso());
                        meta.last_error = Some(e);
                    }
                }
            }
        }
        lock(&self.data).state.last_run_at = Some(now_iso());
        self.persist();
        self.checking.store(false, Ordering::SeqCst);
        sent
    }

    fn check_channel(&self, channel: &Channel) -> Result<usize, String> {
        let loaded = self.net.channel_videos(&channel.id)?;
        let feed = loaded.feed;
        let id = channel.id.clone();

        // What may be new. The uploads list (read when the RSS feed is down) is longer than the feed
        // and does not say which videos are Shorts.
        let candidates: Vec<Video> = if loaded.from_uploads {
            let (seen, skip_shorts) = {
                let d = lock(&self.data);
                (d.state.seen.get(&id).cloned(), d.config.skip_shorts)
            };
            match seen {
                None => feed.videos.clone(), // first run: everything is remembered, nothing sent
                Some(seen) => {
                    let mut fresh = feed::new_uploads(&seen, &feed.videos);
                    if !fresh.is_empty() {
                        match self.net.channel_shorts(&id) {
                            Ok(shorts) => feed::mark_shorts(&mut fresh, &shorts),
                            // Rather late than a Short the user asked not to get: next round.
                            Err(e) if skip_shorts => return Err(e),
                            Err(_) => {}
                        }
                    }
                    fresh
                }
            }
        } else {
            feed.videos.clone()
        };

        // Decide what to send while holding the lock; send without it.
        let (name, to_send, targets) = {
            let mut guard = lock(&self.data);
            let Data { config, state } = &mut *guard;
            let Some(idx) = config.channels.iter().position(|c| c.id == id) else { return Ok(0) };
            if !config.channels[idx].enabled {
                return Ok(0); // paused while the feed was loading
            }
            if !feed.channel_name.is_empty() {
                config.channels[idx].name = feed.channel_name.clone();
            }
            let meta = state.meta.entry(id.clone()).or_default();
            meta.last_checked_at = Some(now_iso());
            meta.last_error = None;
            let mut latest = latest_of(&feed);
            if let (Some(new), Some(old)) = (latest.as_mut(), meta.latest.as_ref()) {
                if new.published.is_empty() && new.id == old.id {
                    *new = old.clone(); // the uploads list has no publish time: keep what the feed said
                }
            }
            meta.latest = latest;
            match feed::diff_videos(state.seen.get(&id), &candidates, config.skip_shorts) {
                Diff::FirstRun { seen } => {
                    state.seen.insert(id.clone(), seen);
                    log(&format!("Bắt đầu theo dõi \"{}\" ({} video hiện có, không gửi lại).", config.channels[idx].name, feed.videos.len()));
                    return Ok(0);
                }
                Diff::Next { to_send, skipped } => {
                    if !skipped.is_empty() {
                        // Shorts skipped by the setting are remembered, so they are never sent later.
                        let current = state.seen.get(&id).cloned().unwrap_or_default();
                        state.seen.insert(id.clone(), feed::remember_ids(&current, &skipped));
                    }
                    if to_send.is_empty() {
                        return Ok(0);
                    }
                    let targets: Vec<Target> = config
                        .bots_for(&config.channels[idx])
                        .into_iter()
                        .map(|b| Target { name: b.name.clone(), token: b.token.clone(), chat_ids: b.chat_ids.clone() })
                        .collect();
                    (config.channels[idx].name.clone(), to_send, targets)
                }
            }
        };

        if targets.iter().all(|t| t.chat_ids.is_empty()) {
            // Not remembered: sent as soon as a bot with recipients is set up.
            lock(&self.data).state.meta.entry(id).or_default().last_error =
                Some("Có video mới nhưng chưa gửi được: chưa có bot Zalo hoặc bot chưa có người nhận.".into());
            return Ok(0);
        }

        let mut sent = 0;
        for video in &to_send {
            let text = feed::build_message(&name, video);
            let mut ok_bots: Vec<String> = Vec::new();
            let mut errors: Vec<String> = Vec::new();
            for target in &targets {
                let token = match win::unprotect(&target.token) {
                    Ok(t) => t,
                    Err(e) => {
                        errors.push(format!("{}: {e}", target.name));
                        continue;
                    }
                };
                let mut bot_ok = false;
                for chat_id in &target.chat_ids {
                    match self.net.zalo_send(&token, chat_id, &text) {
                        Ok(()) => bot_ok = true,
                        Err(e) => {
                            log(&format!("Bot \"{}\" gửi tới {chat_id} thất bại: {e}", target.name));
                            errors.push(format!("{}: {e}", target.name));
                        }
                    }
                }
                if bot_ok {
                    ok_bots.push(target.name.clone());
                }
            }

            {
                let mut guard = lock(&self.data);
                let Data { config, state } = &mut *guard;
                if !config.channels.iter().any(|c| c.id == id) {
                    return Ok(sent); // removed while sending
                }
                let meta: &mut ChannelMeta = state.meta.entry(id.clone()).or_default();
                if let Some(e) = errors.first() {
                    meta.last_error = Some(format!("Gửi Zalo lỗi: {e}"));
                }
                // Remembered once at least one bot delivered it; if all failed, retried next round.
                if !ok_bots.is_empty() {
                    meta.sent_count += 1;
                    let current = state.seen.get(&id).cloned().unwrap_or_default();
                    state.seen.insert(id.clone(), feed::remember_ids(&current, std::slice::from_ref(&video.id)));
                    state.history.insert(
                        0,
                        HistoryItem {
                            at: now_iso(),
                            channel_id: id.clone(),
                            channel_name: name.clone(),
                            video_id: video.id.clone(),
                            title: video.title.clone(),
                            url: video.url.clone(),
                            is_short: video.is_short,
                            bots: ok_bots.clone(),
                        },
                    );
                    state.history.truncate(HISTORY_LIMIT);
                    sent += 1;
                    log(&format!("Đã báo: [{name}] {} — {} (qua {})", video.title, video.url, ok_bots.join(", ")));
                }
            }
            self.persist(); // right away, so a crash cannot cause a duplicate alert
        }
        Ok(sent)
    }

    // ---------- channels ----------

    fn resolve_channel_id(&self, spec: &str) -> Result<String, String> {
        match feed::parse_channel_spec(spec) {
            ChannelSpec::Id(id) => Ok(id),
            ChannelSpec::Page(url) => {
                if let Some(id) = lock(&self.data).state.resolved.get(spec) {
                    return Ok(id.clone());
                }
                if !feed::is_youtube_url(&url) {
                    return Err("Chỉ nhận link YouTube (youtube.com/@tenkenh).".into());
                }
                let html = self.net.fetch_youtube(&url).map_err(|e| {
                    if e.contains("HTTP 404") { "Không tìm thấy kênh này trên YouTube.".to_string() } else { e }
                })?;
                let id = feed::find_channel_id_in_page(&html)
                    .ok_or_else(|| "Không tìm thấy kênh từ link này.".to_string())?;
                lock(&self.data).state.resolved.insert(spec.to_string(), id.clone());
                Ok(id)
            }
        }
    }

    /// Resolve and read the feed (network only). Ok(None) = already followed.
    fn prepare_channel(&self, spec: &str) -> Result<(String, Option<Feed>), String> {
        let id = self.resolve_channel_id(spec)?;
        if lock(&self.data).config.channels.iter().any(|c| c.id == id) {
            return Ok((id, None));
        }
        let loaded = self
            .net
            .channel_videos(&id)
            .map_err(|e| format!("Tìm thấy kênh nhưng không đọc được danh sách video: {e}"))?;
        Ok((id, Some(loaded.feed)))
    }

    /// Add many channels (one per line). Video already on a channel are remembered, not sent.
    pub fn add_channels(&self, inputs: &[String]) -> Res<Vec<AddResult>> {
        let list = feed::split_list(&inputs.join("\n"));
        if list.is_empty() {
            return Err("Hãy dán ít nhất một link kênh hoặc @tên kênh.".into());
        }
        if list.len() > MAX_LINES_PER_ADD {
            return Err(format!("Tối đa {MAX_LINES_PER_ADD} kênh mỗi lần.").into());
        }

        // Network work in parallel, results kept in input order.
        let slots: Vec<Mutex<Option<Result<(String, Option<Feed>), String>>>> =
            list.iter().map(|_| Mutex::new(None)).collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..ADD_WORKERS.min(list.len()) {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::SeqCst);
                        if i >= list.len() {
                            break;
                        }
                        let r = self.prepare_channel(&list[i]);
                        *lock(&slots[i]) = Some(r);
                    }
                });
            }
        });

        let mut results = Vec::with_capacity(list.len());
        {
            let mut guard = lock(&self.data);
            let Data { config, state } = &mut *guard;
            for (spec, slot) in list.iter().zip(slots) {
                let prepared = slot.into_inner().unwrap_or_else(|e| e.into_inner());
                let result = match prepared {
                    None => AddResult { input: spec.clone(), status: "error", message: "Lỗi không xác định.".into() },
                    Some(Err(e)) => AddResult { input: spec.clone(), status: "error", message: e },
                    Some(Ok((id, feed))) => match (config.channels.iter().find(|c| c.id == id), feed) {
                        (Some(existing), _) => AddResult {
                            input: spec.clone(),
                            status: "exists",
                            message: format!("Đã có trong danh sách: {}", existing.name),
                        },
                        (None, None) => {
                            AddResult { input: spec.clone(), status: "error", message: "Lỗi không xác định.".into() }
                        }
                        (None, Some(feed)) => {
                            let name = if feed.channel_name.is_empty() { spec.clone() } else { feed.channel_name.clone() };
                            config.channels.push(Channel {
                                id: id.clone(),
                                name: name.clone(),
                                url: feed::channel_page_url(spec, &id),
                                enabled: true,
                                added_at: now_iso(),
                                bot_ids: None,
                            });
                            let Diff::FirstRun { seen } = feed::diff_videos(None, &feed.videos, false) else {
                                unreachable!()
                            };
                            state.seen.insert(id.clone(), seen);
                            state.meta.insert(
                                id.clone(),
                                ChannelMeta {
                                    latest: latest_of(&feed),
                                    last_checked_at: Some(now_iso()),
                                    last_error: None,
                                    sent_count: 0,
                                },
                            );
                            log(&format!("Đã thêm kênh \"{name}\"."));
                            AddResult { input: spec.clone(), status: "added", message: name }
                        }
                    },
                };
                results.push(result);
            }
        }
        self.persist();
        Ok(results)
    }

    pub fn update_channel(&self, id: &str, enabled: Option<bool>, bot_ids: Option<Option<Vec<String>>>) -> Res<()> {
        let was_enabled = {
            let d = lock(&self.data);
            let channel = d.config.channels.iter().find(|c| c.id == id).ok_or("Không tìm thấy kênh này.")?;
            if let Some(Some(list)) = &bot_ids {
                if list.is_empty() {
                    return Err("Chọn ít nhất 1 bot (hoặc chọn \"Tất cả bot\").".into());
                }
                if list.iter().any(|b| !d.config.bots.iter().any(|x| &x.id == b)) {
                    return Err("Có bot không còn tồn tại, tải lại trang rồi thử lại.".into());
                }
            }
            channel.enabled
        };

        // Re-enabling: videos uploaded while paused are not announced; remember the feed as it is now.
        let primed = if enabled == Some(true) && !was_enabled {
            let loaded = self
                .net
                .channel_videos(id)
                .map_err(|e| UserError(format!("Không bật lại được: {e}")))?;
            Some(loaded.feed)
        } else {
            None
        };

        {
            let mut guard = lock(&self.data);
            let Data { config, state } = &mut *guard;
            let channel = config.channels.iter_mut().find(|c| c.id == id).ok_or("Không tìm thấy kênh này.")?;
            if let Some(feed) = primed {
                let Diff::FirstRun { seen } = feed::diff_videos(None, &feed.videos, false) else { unreachable!() };
                state.seen.insert(id.to_string(), seen);
                let meta = state.meta.entry(id.to_string()).or_default();
                meta.latest = latest_of(&feed);
                meta.last_checked_at = Some(now_iso());
                meta.last_error = None;
            }
            if let Some(e) = enabled {
                channel.enabled = e;
                log(&format!("{} theo dõi \"{}\".", if e { "Bật" } else { "Tạm dừng" }, channel.name));
            }
            if let Some(b) = bot_ids {
                channel.bot_ids = b;
            }
        }
        self.persist();
        Ok(())
    }

    pub fn remove_channel(&self, id: &str) -> Res<()> {
        {
            let mut guard = lock(&self.data);
            let Data { config, state } = &mut *guard;
            let idx = config.channels.iter().position(|c| c.id == id).ok_or("Không tìm thấy kênh này.")?;
            let removed = config.channels.remove(idx);
            state.seen.remove(id);
            state.meta.remove(id);
            state.resolved.retain(|_, v| v != id);
            log(&format!("Đã bỏ theo dõi \"{}\".", removed.name));
        }
        self.persist();
        Ok(())
    }

    // ---------- bots ----------

    fn find_duplicate_bot(&self, token: &str, except: Option<&str>) -> Option<String> {
        let d = lock(&self.data);
        d.config
            .bots
            .iter()
            .filter(|b| Some(b.id.as_str()) != except)
            .find(|b| win::unprotect(&b.token).map(|t| t == token).unwrap_or(false))
            .map(|b| b.name.clone())
    }

    pub fn add_bot(&self, name: &str, token: &str, chat_ids: &[String]) -> Res<String> {
        let token = token.trim();
        check_token_shape(token)?;
        let chat_ids = feed::normalize_chat_ids(chat_ids)?;
        if let Some(existing) = self.find_duplicate_bot(token, None) {
            return Err(format!("Bot này đã có (tên \"{existing}\").").into());
        }
        self.net.zalo_get_me(token)?;
        let protected = win::protect(token)?;
        let id = new_id("b");
        {
            let mut d = lock(&self.data);
            let name = match clean_name(name) {
                n if n.is_empty() => format!("Bot {}", d.config.bots.len() + 1),
                n => n,
            };
            log(&format!("Đã thêm bot \"{name}\"."));
            d.config.bots.push(Bot { id: id.clone(), name, token: protected, chat_ids });
        }
        self.persist();
        Ok(id)
    }

    pub fn update_bot(
        &self,
        id: &str,
        name: Option<&str>,
        token: Option<&str>,
        chat_ids: Option<&[String]>,
    ) -> Res<()> {
        if !lock(&self.data).config.bots.iter().any(|b| b.id == id) {
            return Err("Không tìm thấy bot này.".into());
        }
        let name = match name.map(clean_name) {
            Some(n) if n.is_empty() => return Err("Tên bot không được để trống.".into()),
            other => other,
        };
        let chat_ids = chat_ids.map(feed::normalize_chat_ids).transpose()?;
        let token = match token.map(str::trim).filter(|t| !t.is_empty()) {
            None => None,
            Some(t) => {
                check_token_shape(t)?;
                if let Some(existing) = self.find_duplicate_bot(t, Some(id)) {
                    return Err(format!("Token này đang dùng cho bot \"{existing}\".").into());
                }
                self.net.zalo_get_me(t)?;
                Some(win::protect(t)?)
            }
        };
        {
            let mut d = lock(&self.data);
            let bot = d.config.bots.iter_mut().find(|b| b.id == id).ok_or("Không tìm thấy bot này.")?;
            if let Some(n) = name {
                bot.name = n;
            }
            if let Some(t) = token {
                bot.token = t;
            }
            if let Some(c) = chat_ids {
                bot.chat_ids = c;
            }
        }
        self.persist();
        Ok(())
    }

    pub fn remove_bot(&self, id: &str) -> Res<()> {
        {
            let mut d = lock(&self.data);
            let idx = d.config.bots.iter().position(|b| b.id == id).ok_or("Không tìm thấy bot này.")?;
            let removed = d.config.bots.remove(idx);
            for channel in &mut d.config.channels {
                if let Some(list) = &mut channel.bot_ids {
                    list.retain(|b| b != id);
                    if list.is_empty() {
                        channel.bot_ids = None; // better to alert through every bot than to go silent
                    }
                }
            }
            log(&format!("Đã xoá bot \"{}\".", removed.name));
        }
        self.persist();
        Ok(())
    }

    fn bot_token(&self, id: &str) -> Res<(String, Vec<String>)> {
        let (stored, chats) = {
            let d = lock(&self.data);
            let bot = d.config.bots.iter().find(|b| b.id == id).ok_or("Không tìm thấy bot này.")?;
            (bot.token.clone(), bot.chat_ids.clone())
        };
        Ok((win::unprotect(&stored)?, chats))
    }

    pub fn test_bot(&self, id: &str) -> Res<Vec<SendResult>> {
        let (token, chat_ids) = self.bot_token(id)?;
        if chat_ids.is_empty() {
            return Err("Bot này chưa có người nhận (chat ID).".into());
        }
        Ok(chat_ids
            .into_iter()
            .map(|chat_id| match self.net.zalo_send(&token, &chat_id, TEST_MESSAGE) {
                Ok(()) => SendResult { chat_id, ok: true, error: None },
                Err(e) => SendResult { chat_id, ok: false, error: Some(e) },
            })
            .collect())
    }

    pub fn bot_updates(&self, id: &str) -> Res<Vec<ChatInfo>> {
        let (token, _) = self.bot_token(id)?;
        Ok(self.net.zalo_updates(&token)?)
    }

    // ---------- settings & status ----------

    /// Only the fields that are `Some` change.
    pub fn update_settings(&self, change: SettingsChange) -> Res<()> {
        let SettingsChange { interval_min, skip_shorts, autostart, history_page_size, hide_bots } = change;
        if let Some(n) = interval_min {
            if !(INTERVAL_MIN..=INTERVAL_MAX).contains(&n) {
                return Err(format!("Số phút phải từ {INTERVAL_MIN} đến {INTERVAL_MAX}.").into());
            }
        }
        if let Some(n) = history_page_size {
            if !(HISTORY_PAGE_MIN..=HISTORY_PAGE_MAX).contains(&n) {
                return Err(format!("Số thông báo mỗi trang phải từ {HISTORY_PAGE_MIN} đến {HISTORY_PAGE_MAX}.").into());
            }
        }
        if let Some(on) = autostart {
            if on != win::autostart_enabled() {
                win::set_autostart(on)?;
            }
        }
        let interval_changed = {
            let mut d = lock(&self.data);
            let before = d.config.interval_min;
            if let Some(n) = interval_min {
                d.config.interval_min = n;
            }
            if let Some(s) = skip_shorts {
                d.config.skip_shorts = s;
            }
            if let Some(n) = history_page_size {
                d.config.history_page_size = n;
            }
            if let Some(h) = hide_bots {
                d.config.hide_bots = h;
            }
            before != d.config.interval_min
        };
        self.persist();
        if interval_changed {
            lock(&self.wake).reschedule = true;
            self.wake_cv.notify_all();
        }
        Ok(())
    }

    pub fn tracked_count(&self) -> usize {
        lock(&self.data).config.channels.iter().filter(|c| c.enabled).count()
    }

    // ---------- self-update ----------

    fn fetch_latest_release(&self) -> Result<update::Release, String> {
        update::parse_release(&self.net.fetch_github_json(&self.update_source.api_url)?)
    }

    /// Ask GitHub for the latest release and remember the answer for the UI.
    pub fn check_update(&self) -> Res<()> {
        let result = self.fetch_latest_release();
        let mut u = lock(&self.update);
        u.checked_at = Some(now_iso());
        match result {
            Ok(release) => {
                if update::is_newer(&release.version, env!("CARGO_PKG_VERSION")) {
                    log(&format!("Có bản mới {} trên GitHub.", release.version));
                }
                u.latest = Some(release);
                u.error = None;
                Ok(())
            }
            Err(e) => {
                u.error = Some(e.clone());
                Err(e.into())
            }
        }
    }

    /// Download, verify and swap in the latest release, start it, then quit this process.
    pub fn install_update(&self) -> Res<String> {
        if self.installing.swap(true, Ordering::SeqCst) {
            return Err("Đang cập nhật, chờ một chút.".into());
        }
        let result = self.install_update_inner();
        if result.is_err() {
            self.installing.store(false, Ordering::SeqCst);
        }
        result
    }

    fn install_update_inner(&self) -> Res<String> {
        let current = env!("CARGO_PKG_VERSION");
        let release = self.fetch_latest_release()?; // fresh answer, not the cached one
        if !update::is_newer(&release.version, current) {
            return Err(format!("Bạn đang dùng bản mới nhất ({current}).").into());
        }
        let (Some(exe_url), Some(sha_url)) = (release.exe_url.clone(), release.sha_url.clone()) else {
            return Err("Bản mới chưa có file để tự cập nhật; tải thủ công trên trang GitHub.".into());
        };
        if !self.update_source.allows_download(&exe_url) || !self.update_source.allows_download(&sha_url) {
            return Err("Link tải bản mới không phải của GitHub, đã huỷ.".into());
        }
        log(&format!("Đang tải bản {}…", release.version));
        let sha_file = self.net.fetch_bytes(&sha_url, 4096)?;
        let bytes = self.net.fetch_bytes(&exe_url, update::MAX_EXE_BYTES)?;
        update::verify_exe(&bytes, &String::from_utf8_lossy(&sha_file))?;

        let exe = std::env::current_exe().map_err(|e| UserError(format!("Không tìm được file tool ({e}).")))?;
        self.persist();
        update::swap_exe(&exe, &bytes)?;
        if let Err(e) = win::spawn_detached(&exe, "--background --updated") {
            update::rollback(&exe);
            return Err(format!("Không chạy được bản mới ({e}), đã giữ lại bản cũ.").into());
        }
        log(&format!("Đã cài bản {}, khởi động lại.", release.version));
        // Let the HTTP answer go out, then quit so the new process can take the port.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(600));
            win::request_quit();
        });
        Ok(release.version)
    }

    /// Background check: shortly after start, then every 12 hours (GitHub allows 60 calls/hour).
    pub fn run_update_checks(&self) {
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let _ = self.check_update();
            std::thread::sleep(Duration::from_secs(12 * 3600));
        }
    }

    fn update_snapshot(&self) -> Value {
        let current = env!("CARGO_PKG_VERSION");
        let u = lock(&self.update);
        let newer = u.latest.as_ref().filter(|r| update::is_newer(&r.version, current));
        json!({
            "current": current,
            "available": newer.is_some(),
            "latest": newer,
            "checkedAt": u.checked_at,
            "error": u.error,
            "installing": self.installing.load(Ordering::SeqCst),
        })
    }

    pub fn snapshot(&self) -> Value {
        let next_run = *lock(&self.next_run);
        let update = self.update_snapshot();
        let d = lock(&self.data);
        let bots: Vec<Value> = d
            .config
            .bots
            .iter()
            .map(|b| {
                json!({
                    "id": b.id,
                    "name": b.name,
                    "tokenMasked": win::unprotect(&b.token).map(|t| feed::mask_token(&t)).unwrap_or_else(|_| "(không giải mã được)".into()),
                    "chatIds": b.chat_ids,
                })
            })
            .collect();
        let channels: Vec<Value> = d
            .config
            .channels
            .iter()
            .map(|c| {
                let meta = d.state.meta.get(&c.id).cloned().unwrap_or_default();
                json!({
                    "id": c.id,
                    "name": c.name,
                    "url": c.url,
                    "enabled": c.enabled,
                    "addedAt": c.added_at,
                    "botIds": c.bot_ids,
                    "latest": meta.latest,
                    "lastCheckedAt": meta.last_checked_at,
                    "lastError": meta.last_error,
                    "sentCount": meta.sent_count,
                })
            })
            .collect();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "startedAt": self.started_at,
            "update": update,
            "dataDir": self.store_dir(),
            "settings": {
                "intervalMin": d.config.interval_min,
                "skipShorts": d.config.skip_shorts,
                "autostart": win::autostart_enabled(),
                "historyPageSize": d.config.history_page_size,
                "hideBots": d.config.hide_bots,
            },
            "bots": bots,
            "channels": channels,
            "history": d.state.history,
            "lastRunAt": d.state.last_run_at,
            "nextRunAt": next_run.map(iso),
            "checking": self.checking.load(Ordering::SeqCst),
        })
    }
}

/// Shared handle used by the server, the scheduler and the tray.
pub type SharedApp = Arc<App>;
