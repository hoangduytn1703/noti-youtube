//! Pure helpers: YouTube feed parsing, channel input parsing, message text, diffing.

use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

pub const SEEN_PER_CHANNEL: usize = 100; // the feed lists only the latest 15
pub const FEED_SIZE: usize = 15;
/// How far down the uploads list a known video is looked for (see `new_uploads`).
pub const UPLOADS_WINDOW: usize = 30;
pub const ZALO_TEXT_LIMIT: usize = 2000;

static CHANNEL_ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^UC[A-Za-z0-9_-]{22}$").unwrap());
static CHANNEL_IN_URL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"/channel/(UC[A-Za-z0-9_-]{22})").unwrap());
static HANDLE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)(?:^|youtube\.com/)(@[\w.-]+)").unwrap());
static BARE_YT_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^((www|m|music)\.)?(youtube\.com|youtu\.be)/").unwrap());
static CHAT_ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_.-]{1,128}$").unwrap());
static PAGE_ID_RES: LazyLock<[Regex; 3]> = LazyLock::new(|| {
    [
        Regex::new(r#"<link rel="canonical" href="https://www\.youtube\.com/channel/(UC[A-Za-z0-9_-]{22})""#).unwrap(),
        Regex::new(r#""externalId":"(UC[A-Za-z0-9_-]{22})""#).unwrap(),
        Regex::new(r#""channelId":"(UC[A-Za-z0-9_-]{22})""#).unwrap(),
    ]
});
static TITLE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<title>([^<]*)</title>").unwrap());
static VIDEO_ID_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<yt:videoId>([^<]+)</yt:videoId>").unwrap());
static LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"<link rel="alternate" href="([^"]+)""#).unwrap());
static PUBLISHED_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<published>([^<]+)</published>").unwrap());
static VIDEO_ID_SHAPE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]{11}$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChannelSpec {
    /// Already a channel id (UC...).
    Id(String),
    /// A YouTube page to fetch to find the channel id.
    Page(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub url: String,
    pub published: String,
    pub is_short: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Feed {
    pub channel_name: String,
    pub videos: Vec<Video>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Diff {
    /// First time this channel is seen: remember everything, send nothing.
    FirstRun { seen: Vec<String> },
    /// `to_send` is oldest first; `skipped` are new ids not sent (Shorts when skip_shorts).
    Next { to_send: Vec<Video>, skipped: Vec<String> },
}

pub fn is_channel_id(s: &str) -> bool {
    CHANNEL_ID_RE.is_match(s)
}

/// Turn what the user typed (id, @handle, channel link, video link) into an id or a page to fetch.
pub fn parse_channel_spec(spec: &str) -> ChannelSpec {
    let s = spec.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if is_channel_id(s) {
        return ChannelSpec::Id(s.to_string());
    }
    if let Some(c) = CHANNEL_IN_URL_RE.captures(s) {
        return ChannelSpec::Id(c[1].to_string());
    }
    if s.starts_with('@') {
        return ChannelSpec::Page(format!("https://www.youtube.com/{s}"));
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return ChannelSpec::Page(s.to_string());
    }
    if BARE_YT_RE.is_match(s) {
        return ChannelSpec::Page(format!("https://{s}"));
    }
    ChannelSpec::Page(format!("https://www.youtube.com/@{s}")) // bare handle without "@"
}

/// Only YouTube pages may be fetched to resolve a channel.
pub fn is_youtube_url(url: &str) -> bool {
    let Some(rest) = url.split_once("://").map(|(scheme, rest)| (scheme.to_ascii_lowercase(), rest)) else {
        return false;
    };
    if rest.0 != "https" && rest.0 != "http" {
        return false;
    }
    let host = rest.1.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtu.be"
    )
}

/// A stable link to show for a channel: the @handle page when known, else /channel/UC...
pub fn channel_page_url(spec: &str, channel_id: &str) -> String {
    match HANDLE_RE.captures(spec.trim()) {
        Some(c) => format!("https://www.youtube.com/{}", &c[1]),
        None => format!("https://www.youtube.com/channel/{channel_id}"),
    }
}

/// Find the channel id in a YouTube page (channel page or video page).
pub fn find_channel_id_in_page(html: &str) -> Option<String> {
    PAGE_ID_RES.iter().find_map(|re| re.captures(html).map(|c| c[1].to_string()))
}

/// The channel feed URL with a value that must change on every request: YouTube's cache serves
/// stale copies of the plain URL (seen 10+ minutes old, still listing deleted videos).
pub fn feed_url(channel_id: &str, nonce: u128) -> String {
    format!("https://www.youtube.com/feeds/videos.xml?channel_id={channel_id}&nc={nonce}")
}

pub fn decode_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let tail = &rest[amp..];
        let decoded = tail.find(';').filter(|&semi| semi <= 10).and_then(|semi| {
            let entity = &tail[1..semi];
            let ch = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            ch.map(|c| (c, semi))
        });
        match decoded {
            Some((c, semi)) => {
                out.push(c);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn pick(src: &str, re: &Regex) -> String {
    re.captures(src).map(|c| decode_xml(&c[1]).trim().to_string()).unwrap_or_default()
}

/// Parse the YouTube Atom feed. Entries come newest first.
pub fn parse_feed(xml: &str) -> Feed {
    let mut parts = xml.split("<entry>");
    let head = parts.next().unwrap_or("");
    let videos = parts
        .filter_map(|entry| {
            let id = pick(entry, &VIDEO_ID_RE);
            if id.is_empty() {
                return None;
            }
            let link = pick(entry, &LINK_RE);
            Some(Video {
                title: pick(entry, &TITLE_RE),
                url: if link.is_empty() { format!("https://www.youtube.com/watch?v={id}") } else { link.clone() },
                published: pick(entry, &PUBLISHED_RE),
                is_short: link.contains("/shorts/"),
                id,
            })
        })
        .collect();
    Feed { channel_name: pick(head, &TITLE_RE), videos }
}

// ---------- the uploads playlist: what the check falls back to when the RSS server is down ----------

/// The playlist of everything a channel uploaded, newest first: "UU" + the channel id without "UC".
pub fn uploads_playlist(channel_id: &str) -> String {
    format!("UU{}", channel_id.strip_prefix("UC").unwrap_or(channel_id))
}

/// The same list with Shorts only.
pub fn shorts_playlist(channel_id: &str) -> String {
    format!("UUSH{}", channel_id.strip_prefix("UC").unwrap_or(channel_id))
}

/// Collect every value stored under `key`, in document order for lists. Does not look inside a match.
fn collect<'a>(value: &'a Value, key: &str, found: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                if k == key {
                    found.push(v);
                } else {
                    collect(v, key, found);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect(v, key, found)),
        _ => {}
    }
}

/// Read the uploads playlist as YouTube's page API returns it (asked in English: the playlist is
/// titled "Uploads from <channel>"). No publish time and no Short mark in this list.
pub fn parse_uploads(data: &Value) -> Feed {
    let mut items = Vec::new();
    collect(data, "lockupViewModel", &mut items);
    let mut videos: Vec<Video> = Vec::new();
    for item in items {
        let kind = item.get("contentType").and_then(Value::as_str);
        if !matches!(kind, None | Some("LOCKUP_CONTENT_TYPE_VIDEO")) {
            continue;
        }
        let Some(id) = item.get("contentId").and_then(Value::as_str) else { continue };
        if !VIDEO_ID_SHAPE_RE.is_match(id) || videos.iter().any(|v| v.id == id) {
            continue;
        }
        let title = item
            .pointer("/metadata/lockupMetadataViewModel/title/content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        videos.push(Video {
            id: id.to_string(),
            title,
            url: format!("https://www.youtube.com/watch?v={id}"),
            published: String::new(),
            is_short: false,
        });
    }
    let channel_name = data
        .pointer("/metadata/playlistMetadataRenderer/title")
        .and_then(Value::as_str)
        .and_then(|t| t.strip_prefix("Uploads from "))
        .unwrap_or("")
        .trim()
        .to_string();
    Feed { channel_name, videos }
}

/// Video ids in a channel's Shorts playlist.
pub fn parse_shorts_ids(data: &Value) -> Vec<String> {
    let mut items = Vec::new();
    collect(data, "shortsLockupViewModel", &mut items);
    items
        .iter()
        .filter_map(|item| item.pointer("/onTap/innertubeCommand/reelWatchEndpoint/videoId").and_then(Value::as_str))
        .filter(|id| VIDEO_ID_SHAPE_RE.is_match(id))
        .map(str::to_string)
        .collect()
}

/// Which entries of the uploads list are new. The list is much longer than the RSS feed (100 videos
/// against 15), so "not remembered" does not mean new: new is what stands before the first video we
/// know. With no known video near the top there is no telling, so nothing is new (the RSS feed will
/// say, once it is back). A channel that had no video when it was added has an empty `seen`.
pub fn new_uploads(seen: &[String], videos: &[Video]) -> Vec<Video> {
    if seen.is_empty() {
        return videos.iter().take(FEED_SIZE).cloned().collect();
    }
    let window = &videos[..videos.len().min(UPLOADS_WINDOW)];
    match window.iter().position(|v| seen.contains(&v.id)) {
        Some(first_known) => window[..first_known.min(FEED_SIZE)].to_vec(),
        None => Vec::new(),
    }
}

/// Mark the videos that are Shorts, with the link the RSS feed would give.
pub fn mark_shorts(videos: &mut [Video], shorts: &[String]) {
    for v in videos.iter_mut().filter(|v| shorts.contains(&v.id)) {
        v.is_short = true;
        v.url = format!("https://www.youtube.com/shorts/{}", v.id);
    }
}

pub fn build_message(channel_name: &str, video: &Video) -> String {
    let name = if channel_name.trim().is_empty() { "Kênh YouTube" } else { channel_name };
    let kind = if video.is_short { "Short" } else { "video" };
    let head = format!("🎬 {name} vừa đăng {kind} mới");
    let room = ZALO_TEXT_LIMIT.saturating_sub(head.chars().count() + video.url.chars().count() + 2);
    let title = if video.title.chars().count() > room {
        let mut t: String = video.title.chars().take(room.saturating_sub(1)).collect();
        t.push('…');
        t
    } else {
        video.title.clone()
    };
    format!("{head}\n{title}\n{}", video.url)
}

pub fn diff_videos(seen: Option<&Vec<String>>, videos: &[Video], skip_shorts: bool) -> Diff {
    let Some(seen) = seen else {
        return Diff::FirstRun { seen: videos.iter().take(SEEN_PER_CHANNEL).map(|v| v.id.clone()).collect() };
    };
    let fresh: Vec<&Video> = videos.iter().filter(|v| !seen.contains(&v.id)).collect();
    let skipped = fresh.iter().filter(|v| skip_shorts && v.is_short).map(|v| v.id.clone()).collect();
    let to_send = fresh.into_iter().rev().filter(|v| !(skip_shorts && v.is_short)).cloned().collect();
    Diff::Next { to_send, skipped }
}

/// Put `ids` first (newest), keep the rest of `seen`, cap the list.
pub fn remember_ids(seen: &[String], ids: &[String]) -> Vec<String> {
    ids.iter()
        .chain(seen.iter().filter(|id| !ids.contains(id)))
        .take(SEEN_PER_CHANNEL)
        .cloned()
        .collect()
}

/// Split a free-text list (new lines or commas) into trimmed, unique, non-empty items.
pub fn split_list(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in text.split(['\n', ',', '\r']).map(str::trim).filter(|s| !s.is_empty()) {
        if !out.iter().any(|x| x == item) {
            out.push(item.to_string());
        }
    }
    out
}

pub fn normalize_chat_ids(ids: &[String]) -> Result<Vec<String>, String> {
    let joined = ids.join("\n");
    let list = split_list(&joined);
    if let Some(bad) = list.iter().find(|id| !CHAT_ID_RE.is_match(id)) {
        return Err(format!(
            "Chat ID \"{bad}\" không hợp lệ: chỉ gồm chữ, số, dấu chấm, gạch ngang, gạch dưới."
        ));
    }
    Ok(list)
}

pub fn mask_token(token: &str) -> String {
    let n = token.chars().count();
    if n == 0 {
        return String::new();
    }
    if n <= 8 {
        return "***".into();
    }
    let head: String = token.chars().take(4).collect();
    let tail: String = token.chars().skip(n - 3).collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns="http://www.w3.org/2005/Atom">
 <title>Kênh A &amp; B</title>
 <entry>
  <yt:videoId>NEW00000001</yt:videoId>
  <title>Video &quot;mới&quot; &#39;nhất&#39; &#x1F600;</title>
  <link rel="alternate" href="https://www.youtube.com/watch?v=NEW00000001"/>
  <published>2026-12-22T01:00:00+00:00</published>
 </entry>
 <entry>
  <yt:videoId>SHORT000002</yt:videoId>
  <title>Một short</title>
  <link rel="alternate" href="https://www.youtube.com/shorts/SHORT000002"/>
  <published>2026-12-21T01:00:00+00:00</published>
 </entry>
 <entry>
  <yt:videoId>OLD00000003</yt:videoId>
  <title>Video cũ</title>
  <link rel="alternate" href="https://www.youtube.com/watch?v=OLD00000003"/>
  <published>2026-12-20T01:00:00+00:00</published>
 </entry>
</feed>"#;

    fn ids(v: &[Video]) -> Vec<&str> {
        v.iter().map(|v| v.id.as_str()).collect()
    }

    #[test]
    fn parses_feed_entities_and_shorts() {
        let f = parse_feed(FEED);
        assert_eq!(f.channel_name, "Kênh A & B");
        assert_eq!(ids(&f.videos), ["NEW00000001", "SHORT000002", "OLD00000003"]);
        assert_eq!(f.videos[0].title, "Video \"mới\" 'nhất' 😀");
        assert!(!f.videos[0].is_short);
        assert!(f.videos[1].is_short);
        assert_eq!(f.videos[1].url, "https://www.youtube.com/shorts/SHORT000002");
        assert_eq!(f.videos[2].published, "2026-12-20T01:00:00+00:00");
    }

    #[test]
    fn feed_url_is_unique_per_request() {
        // YouTube's cache serves stale copies of the plain feed URL (minutes old, even listing
        // deleted videos); a URL that changes on every request gets a fresh copy.
        let id = "UCvqCiJlwPK10rSYNsA6u2ZA";
        let a = feed_url(id, 1);
        let b = feed_url(id, 2);
        assert_ne!(a, b);
        assert!(a.starts_with(&format!("https://www.youtube.com/feeds/videos.xml?channel_id={id}&")));
    }

    #[test]
    fn decode_leaves_unknown_entities() {
        assert_eq!(decode_xml("a & b &unknown; &amp;"), "a & b &unknown; &");
    }

    fn vid(id: &str) -> Video {
        Video { id: id.into(), title: id.into(), url: format!("https://www.youtube.com/watch?v={id}"), published: String::new(), is_short: false }
    }

    #[test]
    fn uploads_list_is_read_newest_first() {
        let data = serde_json::json!({
            "metadata": { "playlistMetadataRenderer": { "title": "Uploads from Kênh A & B" } },
            "contents": { "zz": [
                { "lockupViewModel": { "contentId": "AAAAAAAAAA1", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "metadata": { "lockupMetadataViewModel": { "title": { "content": " Video một " } } } } },
                { "lockupViewModel": { "contentId": "AAAAAAAAAA2", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "metadata": { "lockupMetadataViewModel": { "title": { "content": "Video hai" },
                        "nested": { "lockupViewModel": { "contentId": "INNER000001" } } } } } },
                { "lockupViewModel": { "contentId": "PLxxxxxxxxxxxxxxxx", "contentType": "LOCKUP_CONTENT_TYPE_PLAYLIST" } },
                { "lockupViewModel": { "contentId": "bad id\"<>", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO" } },
                { "lockupViewModel": { "contentId": "AAAAAAAAAA1", "contentType": "LOCKUP_CONTENT_TYPE_VIDEO" } },
                { "lockupViewModel": { "contentId": "AAAAAAAAAA3" } }
            ] }
        });
        let f = parse_uploads(&data);
        assert_eq!(f.channel_name, "Kênh A & B");
        assert_eq!(ids(&f.videos), ["AAAAAAAAAA1", "AAAAAAAAAA2", "AAAAAAAAAA3"]);
        assert_eq!(f.videos[0].title, "Video một");
        assert_eq!(f.videos[0].url, "https://www.youtube.com/watch?v=AAAAAAAAAA1");
        assert!(!f.videos[0].is_short && f.videos[0].published.is_empty());
        // An answer in another shape (an error page, a changed format) gives no video, never a wrong one.
        let empty = parse_uploads(&serde_json::json!({ "alerts": [{ "alertRenderer": { "type": "ERROR" } }] }));
        assert!(empty.videos.is_empty() && empty.channel_name.is_empty());
    }

    #[test]
    fn playlist_ids_come_from_the_channel_id() {
        assert_eq!(uploads_playlist("UCvqCiJlwPK10rSYNsA6u2ZA"), "UUvqCiJlwPK10rSYNsA6u2ZA");
        assert_eq!(shorts_playlist("UCvqCiJlwPK10rSYNsA6u2ZA"), "UUSHvqCiJlwPK10rSYNsA6u2ZA");
    }

    #[test]
    fn shorts_are_found_and_marked() {
        let data = serde_json::json!({ "contents": [
            { "richItemRenderer": { "content": { "shortsLockupViewModel": {
                "onTap": { "innertubeCommand": { "reelWatchEndpoint": { "videoId": "SHORT000001" } } } } } } },
            { "richItemRenderer": { "content": { "shortsLockupViewModel": { "onTap": {} } } } }
        ] });
        let shorts = parse_shorts_ids(&data);
        assert_eq!(shorts, ["SHORT000001"]);
        let mut videos = vec![vid("LONG0000001"), vid("SHORT000001")];
        mark_shorts(&mut videos, &shorts);
        assert!(!videos[0].is_short && videos[1].is_short);
        assert_eq!(videos[1].url, "https://www.youtube.com/shorts/SHORT000001");
        assert_eq!(videos[0].url, "https://www.youtube.com/watch?v=LONG0000001");
    }

    #[test]
    fn only_uploads_above_a_known_video_are_new() {
        let list: Vec<Video> = (0..100).map(|i| vid(&format!("V{i:010}"))).collect();
        let known = |range: std::ops::Range<usize>| -> Vec<String> { range.map(|i| format!("V{i:010}")).collect() };

        // The RSS feed remembered 15 videos; the other 85 of the uploads list are old, not new.
        assert!(new_uploads(&known(0..15), &list).is_empty());
        // Two uploads since: only those two, newest first (diff_videos turns them oldest first).
        assert_eq!(ids(&new_uploads(&known(2..17), &list)), ["V0000000000", "V0000000001"]);
        // The newest known video was deleted: the next known one still marks the line.
        assert_eq!(ids(&new_uploads(&known(3..17), &list)), ["V0000000000", "V0000000001", "V0000000002"]);
        // Many uploads since: never more than the RSS feed would have listed.
        assert_eq!(new_uploads(&known(20..40), &list).len(), FEED_SIZE);
        // No known video near the top: no telling, so nothing is sent.
        assert!(new_uploads(&known(40..60), &list).is_empty());
        assert!(new_uploads(&["OTHER000001".to_string()], &list).is_empty());
        // The channel had no video when it was added: whatever is there now is new.
        assert_eq!(ids(&new_uploads(&[], &list[..2])), ["V0000000000", "V0000000001"]);
        assert!(new_uploads(&known(0..15), &[]).is_empty());

        // Through the normal diff: sent oldest first, a Short held back by the setting is remembered.
        let seen = known(2..17);
        let mut fresh = new_uploads(&seen, &list);
        mark_shorts(&mut fresh, &["V0000000000".to_string()]);
        let Diff::Next { to_send, skipped } = diff_videos(Some(&seen), &fresh, true) else { panic!() };
        assert_eq!(ids(&to_send), ["V0000000001"]);
        assert_eq!(skipped, ["V0000000000"]);
    }

    #[test]
    fn first_run_remembers_and_sends_nothing() {
        let f = parse_feed(FEED);
        assert_eq!(
            diff_videos(None, &f.videos, false),
            Diff::FirstRun { seen: vec!["NEW00000001".into(), "SHORT000002".into(), "OLD00000003".into()] }
        );
    }

    #[test]
    fn later_runs_send_unseen_oldest_first() {
        let f = parse_feed(FEED);
        let seen = vec!["OLD00000003".to_string()];
        let Diff::Next { to_send, skipped } = diff_videos(Some(&seen), &f.videos, false) else { panic!() };
        assert_eq!(ids(&to_send), ["SHORT000002", "NEW00000001"]);
        assert!(skipped.is_empty());
        let Diff::Next { to_send, skipped } = diff_videos(Some(&seen), &f.videos, true) else { panic!() };
        assert_eq!(ids(&to_send), ["NEW00000001"]);
        assert_eq!(skipped, ["SHORT000002"]);
    }

    #[test]
    fn remember_puts_new_first_without_duplicates() {
        let r = remember_ids(&["a".into(), "b".into()], &["c".into(), "a".into()]);
        assert_eq!(r, ["c", "a", "b"]);
    }

    #[test]
    fn channel_specs() {
        let id = "UCBR8-60-B28hp2BmDPdntcQ";
        assert_eq!(parse_channel_spec(id), ChannelSpec::Id(id.into()));
        assert_eq!(
            parse_channel_spec(&format!("https://www.youtube.com/channel/{id}/videos")),
            ChannelSpec::Id(id.into())
        );
        assert_eq!(parse_channel_spec(" @YouTube "), ChannelSpec::Page("https://www.youtube.com/@YouTube".into()));
        assert_eq!(parse_channel_spec("\"@YouTube\""), ChannelSpec::Page("https://www.youtube.com/@YouTube".into()));
        assert_eq!(parse_channel_spec("youtube.com/@YouTube"), ChannelSpec::Page("https://youtube.com/@YouTube".into()));
        assert_eq!(parse_channel_spec("youtu.be/abc"), ChannelSpec::Page("https://youtu.be/abc".into()));
        assert_eq!(parse_channel_spec("YouTube"), ChannelSpec::Page("https://www.youtube.com/@YouTube".into()));
    }

    #[test]
    fn only_youtube_hosts_are_fetched() {
        assert!(is_youtube_url("https://www.youtube.com/@x"));
        assert!(is_youtube_url("https://youtu.be/abc?t=1"));
        assert!(is_youtube_url("HTTPS://M.YOUTUBE.COM/watch?v=1"));
        assert!(!is_youtube_url("https://evil.example/youtube.com/@x"));
        assert!(!is_youtube_url("https://youtube.com.evil.example/"));
        assert!(!is_youtube_url("file:///C:/x"));
        assert!(!is_youtube_url("http://192.168.1.1/"));
    }

    #[test]
    fn page_url_prefers_handle() {
        let id = "UCBR8-60-B28hp2BmDPdntcQ";
        assert_eq!(channel_page_url("https://www.youtube.com/@YouTube/videos", id), "https://www.youtube.com/@YouTube");
        assert_eq!(channel_page_url("@YouTube", id), "https://www.youtube.com/@YouTube");
        assert_eq!(channel_page_url("https://www.youtube.com/watch?v=x", id), format!("https://www.youtube.com/channel/{id}"));
    }

    #[test]
    fn finds_channel_id_in_pages() {
        let id = "UCBR8-60-B28hp2BmDPdntcQ";
        let canonical = format!(r#"<link rel="canonical" href="https://www.youtube.com/channel/{id}">"#);
        assert_eq!(find_channel_id_in_page(&canonical).as_deref(), Some(id));
        assert_eq!(find_channel_id_in_page(&format!(r#"x"channelId":"{id}"y"#)).as_deref(), Some(id));
        assert_eq!(find_channel_id_in_page("nothing here"), None);
    }

    #[test]
    fn message_has_channel_title_url_and_fits() {
        let v = Video {
            id: "1".into(),
            title: "x".repeat(5000),
            url: "https://youtu.be/1".into(),
            published: String::new(),
            is_short: false,
        };
        let msg = build_message("Kênh A", &v);
        assert!(msg.starts_with("🎬 Kênh A vừa đăng video mới\n"));
        assert!(msg.ends_with("\nhttps://youtu.be/1"));
        assert!(msg.chars().count() <= ZALO_TEXT_LIMIT);
        let short = Video { is_short: true, title: "t".into(), ..v };
        assert_eq!(build_message("", &short), "🎬 Kênh YouTube vừa đăng Short mới\nt\nhttps://youtu.be/1");
    }

    #[test]
    fn lists_and_chat_ids() {
        assert_eq!(split_list(" a, b\nc ,, \r\nb"), ["a", "b", "c"]);
        assert_eq!(normalize_chat_ids(&["abc.123".into(), " abc.123 \nx_y-z".into()]).unwrap(), ["abc.123", "x_y-z"]);
        assert!(normalize_chat_ids(&["bad id!".into()]).is_err());
    }

    #[test]
    fn masks_tokens() {
        assert_eq!(mask_token(""), "");
        assert_eq!(mask_token("short"), "***");
        assert_eq!(mask_token("1234567890:abcdefXYZ"), "1234…XYZ");
    }
}
