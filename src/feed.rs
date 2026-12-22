//! Pure helpers: YouTube feed parsing, channel input parsing, message text, diffing.

use regex::Regex;
use std::sync::LazyLock;

pub const SEEN_PER_CHANNEL: usize = 100; // the feed lists only the latest 15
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
