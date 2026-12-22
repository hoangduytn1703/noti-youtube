//! Outbound HTTP: YouTube pages/feeds and the Zalo Bot API.

use serde_json::{Value, json};
use std::time::Duration;
use ureq::Agent;

const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const ZALO_API: &str = "https://bot-api.zaloplatforms.com";

pub struct Net {
    youtube: Agent,
    zalo: Agent,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatInfo {
    pub chat_id: String,
    pub name: String,
    pub chat_type: String,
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
        Self { youtube: agent(25), zalo: agent(45) }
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
            return Err(format!("YouTube trả lỗi HTTP {status}"));
        }
        res.body_mut()
            .with_config()
            .limit(15 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("Không đọc được dữ liệu YouTube: {}", short_error(&e)))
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
