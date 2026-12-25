//! Data saved on disk: config.json (edited from the UI) and state.json (written by the checker).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const DEFAULT_INTERVAL_MIN: u32 = 5;
pub const INTERVAL_MIN: u32 = 1;
pub const INTERVAL_MAX: u32 = 1440;
pub const HISTORY_LIMIT: usize = 100;
/// How many "Đã báo gần đây" rows the page shows at a time.
pub const HISTORY_PAGE_DEFAULT: u32 = 10;
pub const HISTORY_PAGE_MIN: u32 = 5;
pub const HISTORY_PAGE_MAX: u32 = 50;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub bots: Vec<Bot>,
    pub channels: Vec<Channel>,
    pub interval_min: u32,
    pub skip_shorts: bool,
    pub history_page_size: u32,
    /// The user asked to hide the "Bot Zalo" card; the page still shows it while a bot needs attention.
    pub hide_bots: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            bots: Vec::new(),
            channels: Vec::new(),
            interval_min: DEFAULT_INTERVAL_MIN,
            skip_shorts: false,
            history_page_size: HISTORY_PAGE_DEFAULT,
            hide_bots: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bot {
    pub id: String,
    pub name: String,
    /// Protected with Windows DPAPI ("dpapi:<base64>"); never sent to the browser.
    pub token: String,
    #[serde(default)]
    pub chat_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub id: String,
    pub name: String,
    pub url: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub added_at: String,
    /// None = every bot (including bots added later); Some = only these bots.
    #[serde(default)]
    pub bot_ids: Option<Vec<String>>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    /// What the user typed (handle / URL) -> channel id.
    pub resolved: HashMap<String, String>,
    /// Channel id -> latest seen video ids (newest first).
    pub seen: HashMap<String, Vec<String>>,
    pub meta: HashMap<String, ChannelMeta>,
    pub history: Vec<HistoryItem>,
    pub last_run_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ChannelMeta {
    pub latest: Option<LatestVideo>,
    pub last_checked_at: Option<String>,
    pub last_error: Option<String>,
    pub sent_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestVideo {
    pub id: String,
    pub title: String,
    pub url: String,
    pub published: String,
    pub is_short: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub at: String,
    pub channel_id: String,
    pub channel_name: String,
    pub video_id: String,
    pub title: String,
    pub url: String,
    pub is_short: bool,
    #[serde(default)]
    pub bots: Vec<String>,
}

impl Config {
    /// Drop invalid or duplicate entries that a hand-edited file could contain.
    pub fn sanitize(mut self) -> Self {
        if !(INTERVAL_MIN..=INTERVAL_MAX).contains(&self.interval_min) {
            self.interval_min = DEFAULT_INTERVAL_MIN;
        }
        if !(HISTORY_PAGE_MIN..=HISTORY_PAGE_MAX).contains(&self.history_page_size) {
            self.history_page_size = HISTORY_PAGE_DEFAULT;
        }
        let mut seen_bots: Vec<String> = Vec::new();
        self.bots.retain(|b| {
            let ok = !b.id.is_empty() && !b.token.is_empty() && !seen_bots.contains(&b.id);
            seen_bots.push(b.id.clone());
            ok
        });
        let mut seen_channels: Vec<String> = Vec::new();
        self.channels.retain(|c| {
            let ok = crate::feed::is_channel_id(&c.id) && !seen_channels.contains(&c.id);
            seen_channels.push(c.id.clone());
            ok
        });
        let bot_ids: Vec<String> = self.bots.iter().map(|b| b.id.clone()).collect();
        for c in &mut self.channels {
            if let Some(list) = &mut c.bot_ids {
                list.retain(|id| bot_ids.contains(id));
                if list.is_empty() {
                    c.bot_ids = None;
                }
            }
        }
        self
    }

    /// Bots that should announce uploads of this channel.
    pub fn bots_for(&self, channel: &Channel) -> Vec<&Bot> {
        match &channel.bot_ids {
            None => self.bots.iter().collect(),
            Some(ids) => self.bots.iter().filter(|b| ids.contains(&b.id)).collect(),
        }
    }
}

impl State {
    pub fn sanitize(mut self) -> Self {
        self.history.truncate(HISTORY_LIMIT);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(id: &str) -> Bot {
        Bot { id: id.into(), name: id.into(), token: "dpapi:x".into(), chat_ids: vec![] }
    }

    fn channel(bot_ids: Option<Vec<&str>>) -> Channel {
        Channel {
            id: "UCBR8-60-B28hp2BmDPdntcQ".into(),
            name: "c".into(),
            url: String::new(),
            enabled: true,
            added_at: String::new(),
            bot_ids: bot_ids.map(|v| v.into_iter().map(String::from).collect()),
        }
    }

    #[test]
    fn bots_for_channel() {
        let cfg = Config { bots: vec![bot("a"), bot("b")], ..Default::default() };
        let names = |c: &Channel| cfg.bots_for(c).iter().map(|b| b.id.clone()).collect::<Vec<_>>();
        assert_eq!(names(&channel(None)), ["a", "b"]);
        assert_eq!(names(&channel(Some(vec!["b"]))), ["b"]);
    }

    #[test]
    fn sanitize_drops_bad_entries_and_dangling_bot_ids() {
        let mut bad_channel = channel(None);
        bad_channel.id = "nope".into();
        let cfg = Config {
            bots: vec![bot("a"), bot("a"), Bot { token: String::new(), ..bot("c") }],
            channels: vec![channel(Some(vec!["gone"])), channel(None), bad_channel],
            interval_min: 0,
            history_page_size: 0,
            ..Default::default()
        }
        .sanitize();
        assert_eq!(cfg.bots.len(), 1);
        assert_eq!(cfg.channels.len(), 1);
        assert_eq!(cfg.channels[0].bot_ids, None, "a list of only removed bots falls back to all bots");
        assert_eq!(cfg.interval_min, DEFAULT_INTERVAL_MIN);
        assert_eq!(cfg.history_page_size, HISTORY_PAGE_DEFAULT);
    }

    #[test]
    fn old_files_without_new_fields_still_load() {
        let cfg: Config = serde_json::from_str(
            r#"{"chatIds":["x"],"intervalMin":10,"channels":[{"id":"UCBR8-60-B28hp2BmDPdntcQ","name":"YouTube","url":"u"}]}"#,
        )
        .unwrap();
        assert_eq!(cfg.interval_min, 10);
        assert!(cfg.channels[0].enabled);
        assert_eq!(cfg.channels[0].bot_ids, None);
        assert_eq!(cfg.history_page_size, HISTORY_PAGE_DEFAULT);
        assert!(!cfg.hide_bots);
        let state: State = serde_json::from_str(r#"{"seen":{"UC":["a"]},"history":[]}"#).unwrap();
        assert_eq!(state.seen["UC"], ["a"]);
    }
}
