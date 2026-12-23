//! Outbound HTTP: YouTube pages/feeds and the Zalo Bot API.

use crate::feed::{self, Feed};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::Agent;

const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const ZALO_API: &str = "https://bot-api.zaloplatforms.com";
/// The API YouTube's own pages load their lists from.
const YT_BROWSE: &str = "https://www.youtube.com/youtubei/v1/browse?prettyPrint=false";
const YT_CLIENT_VERSION: &str = "2.20251201.00.00";
const RSS_TRIES: u32 = 2;
const RSS_RETRY_PAUSE: Duration = Duration::from_millis(700);

pub struct Net {
    youtube: Agent,
    zalo: Agent,
    github: Agent,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatInfo {
    pub chat_id: String,
    pub name: String,
    pub chat_type: String,
}

/// A channel's videos, newest first, and where the list came from.
pub struct ChannelVideos {
    pub feed: Feed,
    /// Read from the uploads playlist because the RSS feed did not answer: a longer list, without
    /// publish times or Short marks (see `feed::new_uploads`).
    pub from_uploads: bool,
}

fn fresh_feed_url(channel_id: &str) -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    feed::feed_url(channel_id, nanos)
}

fn youtube_status_error(status: u16) -> String {
    if status >= 500 || status == 429 {
        format!("YouTube đang lỗi tạm thời (HTTP {status})")
    } else {
        format!("YouTube trả lỗi HTTP {status}")
    }
}

fn agent(timeout_secs: u64) -> Agent {
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .http_status_as_error(false)
        .user_agent(USER_AGENT)
        .build()
        .into()
}

fn short_error(err: &ureq::Error) -> String {
    match err {
        ureq::Error::Timeout(_) => "hết thời gian chờ".into(),
        ureq::Error::HostNotFound => "không tìm thấy máy chủ (mất mạng?)".into(),
        ureq::Error::Io(e) => format!("lỗi mạng: {}", e.kind()),
        _ => "lỗi kết nối".into(),
    }
}

impl Net {
    pub fn new() -> Self {
        Self { youtube: agent(25), zalo: agent(45), github: agent(180) }
    }

    /// GET a YouTube page or feed as text.
    pub fn fetch_youtube(&self, url: &str) -> Result<String, String> {
        let mut res = self
            .youtube
            .get(url)
            .header("Accept-Language", "en-US,en;q=0.8")
            .call()
            .map_err(|e| format!("Không tải được YouTube: {}", short_error(&e)))?;
        let status = res.status().as_u16();
        if status != 200 {
            return Err(youtube_status_error(status));
        }
        res.body_mut()
            .with_config()
            .limit(15 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("Không đọc được dữ liệu YouTube: {}", short_error(&e)))
    }

    /// Read a playlist the way a YouTube page does (about 1.3 MB of JSON for 100 videos, ~50 KB on the wire).
    fn fetch_playlist(&self, playlist_id: &str) -> Result<Value, String> {
        let body = json!({
            "context": { "client": { "clientName": "WEB", "clientVersion": YT_CLIENT_VERSION, "hl": "en", "gl": "US" } },
            "browseId": format!("VL{playlist_id}"),
        });
        let mut res = self
            .youtube
            .post(YT_BROWSE)
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|e| format!("Không tải được YouTube: {}", short_error(&e)))?;
        let status = res.status().as_u16();
        if status != 200 {
            return Err(youtube_status_error(status));
        }
        let text = res
            .body_mut()
            .with_config()
            .limit(15 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("Không đọc được dữ liệu YouTube: {}", short_error(&e)))?;
        serde_json::from_str(&text).map_err(|_| "Dữ liệu YouTube không hợp lệ.".to_string())
    }

    /// A channel's latest videos. The RSS feed first; YouTube's RSS server has days when it answers
    /// most requests with HTTP 503 (23/12: about 85 % of them, any channel), so when it fails the
    /// uploads playlist is read instead. The error returned is the RSS one.
    pub fn channel_videos(&self, channel_id: &str) -> Result<ChannelVideos, String> {
        let mut rss_error = String::new();
        for attempt in 0..RSS_TRIES {
            if attempt > 0 {
                std::thread::sleep(RSS_RETRY_PAUSE);
            }
            match self.fetch_youtube(&fresh_feed_url(channel_id)) {
                Ok(xml) => return Ok(ChannelVideos { feed: feed::parse_feed(&xml), from_uploads: false }),
                Err(e) => rss_error = e,
            }
        }
        match self.fetch_playlist(&feed::uploads_playlist(channel_id)).map(|data| feed::parse_uploads(&data)) {
            // An empty list may be a changed format: never take it for "this channel has no video".
            Ok(feed) if !feed.videos.is_empty() => Ok(ChannelVideos { feed, from_uploads: true }),
            _ => Err(rss_error),
        }
    }

    /// Ids of the channel's latest Shorts (the uploads playlist does not say which videos are Shorts).
    pub fn channel_shorts(&self, channel_id: &str) -> Result<Vec<String>, String> {
        self.fetch_playlist(&feed::shorts_playlist(channel_id)).map(|data| feed::parse_shorts_ids(&data))
    }

    /// GET JSON from the GitHub API (releases).
    pub fn fetch_github_json(&self, url: &str) -> Result<Value, String> {
        let mut res = self
            .github
            .get(url)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(|e| format!("Không kết nối được GitHub: {}", short_error(&e)))?;
        match res.status().as_u16() {
            200 => {}
            404 => return Err("Chưa có bản phát hành nào trên GitHub.".into()),
            403 | 429 => return Err("GitHub đang giới hạn số lần hỏi, thử lại sau ít phút.".into()),
            s => return Err(format!("GitHub trả lỗi HTTP {s}")),
        }
        let text = res.body_mut().read_to_string().map_err(|e| format!("Không đọc được dữ liệu GitHub: {}", short_error(&e)))?;
        serde_json::from_str(&text).map_err(|_| "Dữ liệu GitHub không hợp lệ.".to_string())
    }

    /// Download a release file (follows GitHub's redirect to its file host).
    pub fn fetch_bytes(&self, url: &str, limit: u64) -> Result<Vec<u8>, String> {
        let mut res = self
            .github
            .get(url)
            .call()
            .map_err(|e| format!("Không tải được bản mới: {}", short_error(&e)))?;
        let status = res.status().as_u16();
        if status != 200 {
            return Err(format!("Tải bản mới bị lỗi HTTP {status}"));
        }
        res.body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|e| format!("Tải bản mới bị gián đoạn: {}", short_error(&e)))
    }

    /// Call a Zalo Bot API method. Error texts never contain the token or the request URL.
    pub fn zalo(&self, token: &str, method: &str, body: &Value) -> Result<Value, String> {
        let url = format!("{ZALO_API}/bot{token}/{method}");
        let mut res = self
            .zalo
            .post(&url)
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|e| format!("Không gọi được Zalo: {}", short_error(&e)))?;
        let status = res.status().as_u16();
        let text = res.body_mut().read_to_string().unwrap_or_default();
        let data: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if status == 200 && data.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(data.get("result").cloned().unwrap_or(Value::Null));
        }
        let reason = data
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| data.get("error_code").map(|c| format!("mã {c}")))
            .unwrap_or_else(|| format!("HTTP {status}"));
        Err(format!("Zalo báo lỗi: {}", reason.replace(token, "***")))
    }

    /// Check a token; returns the bot's account name.
    pub fn zalo_get_me(&self, token: &str) -> Result<String, String> {
        let result = self.zalo(token, "getMe", &json!({})).map_err(|e| {
            if e.contains("Unauthorized") || e.contains("HTTP 401") || e.contains("HTTP 404") {
                "Token không hợp lệ.".to_string()
            } else {
                e
            }
        })?;
        Ok(result.get("account_name").and_then(Value::as_str).unwrap_or_default().to_string())
    }

    pub fn zalo_send(&self, token: &str, chat_id: &str, text: &str) -> Result<(), String> {
        self.zalo(token, "sendMessage", &json!({ "chat_id": chat_id, "text": text })).map(|_| ())
    }

    /// Wait up to ~20 s for messages sent to the bot and list who sent them.
    pub fn zalo_updates(&self, token: &str) -> Result<Vec<ChatInfo>, String> {
        let result = match self.zalo(token, "getUpdates", &json!({ "timeout": 20 })) {
            Ok(r) => r,
            // Zalo answers a long poll that saw no message with ok:false "Request timeout".
            Err(e) if e.to_ascii_lowercase().contains("request timeout") => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let updates = match result {
            Value::Array(items) => items,
            Value::Null => Vec::new(),
            other => vec![other],
        };
        let mut chats: Vec<ChatInfo> = Vec::new();
        for update in updates {
            let Some(message) = update.get("message") else { continue };
            let Some(chat_id) = message.pointer("/chat/id").and_then(Value::as_str) else { continue };
            if chats.iter().any(|c| c.chat_id == chat_id) {
                continue;
            }
            chats.push(ChatInfo {
                chat_id: chat_id.to_string(),
                name: message.pointer("/from/display_name").and_then(Value::as_str).unwrap_or("?").to_string(),
                chat_type: message.pointer("/chat/chat_type").and_then(Value::as_str).unwrap_or("").to_string(),
            });
        }
        Ok(chats)
    }
}
