# noti-youtube

Windows tray app (Rust, single exe `NotiYouTube.exe`): polls YouTube channel RSS feeds and sends a Zalo Bot message (channel, title, URL) for each new upload. Several channels and several Zalo bots; each channel picks its bots (default: all).
Local web UI + JSON API on **http://localhost:4730** (fixed port, bound to 127.0.0.1; the port is also the single-instance lock). UI text is Vietnamese; user guide `README.md` + `packaging/HUONG-DAN.txt`.
Repo: **public** `git@github.com:hoangduytn1703/noti-youtube.git` (public by the director's choice, so friends can download releases). Never commit tokens, chat ids or data files. Releases on GitHub carry `dist\NotiYouTube-<version>-windows-x64.zip`.
Process docs: `docs/company/cloud-multi-bot/` (the cloud/Vercel plan was dropped on 22/12; the director chose a local Windows tool).

## Layout
- `src/main.rs`: entry. Single instance (bind 4730, else ping `/api/ping` and open the browser), tray icon (`tray-icon` 0.27 + plain Win32 message loop; menu events via `MenuEvent::set_event_handler` taking an `Arc`), threads for the server and the scheduler. `windows_subsystem = "windows"` only in release.
- `src/app.rs`: `App` = config/state in a `Mutex`, the periodic check (`run_scheduler`, `check_all`), and every operation the UI calls. Network calls never hold the data lock. `persist()` takes `save_lock` before copying so the newest snapshot is written last.
- `src/server.rs`: `tiny_http`, one thread per request. Guards: Host must be `localhost:4730`/`127.0.0.1:4730`; writes need `Content-Type: application/json` and a same-origin `Origin` if present. Serves `ui/index.html` (embedded with `include_str!`) with a CSP. Has an HTTP test with raw TCP.
- `src/net.rs`: `ureq` 3 agents (YouTube 25 s, Zalo 45 s; `http_status_as_error(false)`). Error texts never include the token or URL. `channel_videos(id)` is the one way to read a channel: RSS feed (2 tries), then the uploads playlist (see Gotchas).
- `src/feed.rs`: pure helpers + most unit tests (feed parsing, uploads-playlist parsing, channel input parsing, diffing, message text).
- `dev/linux/`: a second small crate that includes `src/*.rs` by path with a stand-in `win.rs`, so the core (web UI, API, scheduler) builds, tests and runs on Linux without the tray: `cd dev/linux && cargo test`, `NOTIYT_DATA_DIR=<dir> cargo run`. Tokens are only base64 there. The Windows-only parts (`main.rs`, `win.rs`, `icon.rs`, `build.rs`) are not compiled by it.
- `src/model.rs`: `Config` / `State` serde types (camelCase, tolerant of old files) and `sanitize()`.
- `src/store.rs`: files in `%APPDATA%\NotiYouTube` (override with env `NOTIYT_DATA_DIR` for dev/tests), atomic writes, `app.log` (rotated at 1 MB).
- `src/win.rs`: DPAPI (`dpapi:<base64>`; plain values are read as-is), HKCU Run value `NotiYouTube` = `"<exe>" --background`, `ShellExecuteW`, `MessageBoxW`, local time.
- `src/update.rs`: self-update from GitHub Releases (`releases/latest` of this repo): needs assets `NotiYouTube.exe` + `NotiYouTube.exe.sha256` (sha256sum format, made by `package.ps1` in `dist\release\`). Only newer versions; downloads only from https github.com / *.githubusercontent.com; checks MZ header + SHA256; renames the running exe to `<name>.old.exe`, writes the new one in place, starts it with `--background --updated` via `win::spawn_detached`, quits; the new process waits up to 20 s for the port and deletes the `.old.exe`. App side: `App::check_update` / `install_update` / `run_update_checks` (20 s after start, then every 12 h); API `POST /api/update/check`, `POST /api/update/install`; status has `update` and `startedAt` (the UI polls `startedAt` to see the restart).
- `src/icon.rs`: icon drawn in code; used for the tray and, via `build.rs` (`#[path]` include), the exe .ico + VERSIONINFO (`embed-resource`).
- `ui/index.html`: whole UI, vanilla JS, renders with `textContent` only (channel names, titles and Zalo names are untrusted).
- `packaging/`: `package.ps1` (test unless `-SkipTests`, release build, zip into `dist/`), `HUONG-DAN.txt` (guide shipped in the zip).
- The first Node.js version was deleted on 22/12 at the director's request (it only lives in this conversation's history, not in git).

## Behaviour to keep
- Adding a channel (or re-enabling a paused one) primes it: the current feed is remembered and nothing is sent.
- A video is remembered once at least one bot delivered it; if all failed, or no bot has recipients, it is retried next round. State is saved right after each delivered video.
- `botIds: null` = every bot including future ones; removing a bot that leaves a channel's list empty resets it to null (alert through all bots rather than go silent).
- Shorts are detected by `/shorts/` in the feed link; with `skipShorts` they are remembered without sending.
- Channel pages are fetched only for YouTube hosts (`feed::is_youtube_url`).
- Never log or return a token; the UI only gets `tokenMasked`.
- Two display settings live in `config.json` (so every browser sees the same page) and travel through `PUT /api/settings` (`app::SettingsChange`, only the fields sent change): `historyPageSize` (5-50, default 10; the status carries the whole history, up to `HISTORY_LIMIT` 100, and the page cuts it into pages with "Mới hơn / Cũ hơn") and `hideBots`. A hidden "Bot Zalo" card still shows itself while a bot needs the user (`botsNeedUser` in `ui/index.html`: no bot, a bot without recipients, an edit panel open); keep that, or a user who hid the card never sees the connect panel. Added in 1.1.3 after a user said the bot card and the long log took too much room.
- The bot never answers Zalo messages by itself. A bot without recipients shows the "connect" panel (`connectPanel` / `connectBot` in `ui/index.html`): the page long-polls `POST /api/bots/{id}/updates` (at most 9 rounds, started automatically only right after the bot is added, otherwise by a button), saves the single chat it finds as the recipient and sends the test message, which is the reply the user sees in Zalo. Several chats: the user picks. Added 23/12 after a friend typed "Lấy chat ID" into Zalo and waited for an answer; UI-only change, tested with a fake API + Playwright on Linux; released in 1.1.1.

## Gotchas
- YouTube's RSS server (`/feeds/videos.xml`, header `server: YouTube RSS Feeds server`) has outages where it answers most requests with HTTP 503 at random, for every channel and from any network (23/12: 85 % of requests; a friend's install showed the error on all four channels). Retrying is not enough, so `net::channel_videos` falls back to the uploads playlist `UU<id without UC>` read through the page API (`POST youtubei/v1/browse`, `browseId: VL<playlist>`, client WEB, `hl: en`; ~50 KB gzipped, 100 videos as `lockupViewModel` items, no publish time, no Short mark). Rules that keep the fallback from sending old videos: only entries **before the first remembered video** within the top 30 count as new, at most 15 (`feed::new_uploads`); an empty answer is a failure, never "no videos"; Shorts are told apart by reading the `UUSH<id>` playlist only when there is something new (if that fails and `skipShorts` is on, the round fails and is retried). Measured on six channels: the 15 RSS entries are exactly the first 15 of the uploads list, same order, so switching sources does not re-announce anything. The page API format is undocumented and may change: a change shows as the RSS error coming back, not as wrong alerts.
- Feed requests must use a unique URL (`feed::feed_url(id, nonce)`, `&nc=<nanos>`): YouTube's cache served the plain feed URL 10+ minutes stale (still listing deleted videos, missing a new public one) on 3 of 4 requests (22/12, fixed in 1.0.1).
- Never start the app (or any long-lived child) with `std::process::Command`: it always inherits handles, and tiny_http's `try_clone`d connection sockets are inheritable, so the child keeps old browser connections open and the UI hangs. Use `win::spawn_detached` (`CreateProcessW`, bInheritHandles = FALSE); test `win::tests::spawned_process_does_not_keep_our_sockets_open`.
- Dev/test overrides: `NOTIYT_DATA_DIR`, `NOTIYT_PORT` (run a test copy next to the real one on 4730), `NOTIYT_UPDATE_URL` (fake release server; http allowed only on its host).
- The director's own instance runs from `dist\NotiYouTube.exe` (since 1.1.0 it updates itself from GitHub). `package.ps1` writes to `dist\release\` and the zip, never to `dist\NotiYouTube.exe`.
- MinGW always links its own `default-manifest.o`; do not add another manifest in `build.rs` (".rsrc merge failure"). DPI awareness is set at runtime (`SetProcessDpiAwarenessContext`).
- Zalo `getUpdates` (the "Lấy chat ID" button) steals updates from any other program long-polling the same bot (the director's bot is shared with `flow-AI/video-autopilot`).
- The exe is unsigned: SmartScreen warns on first run.
- The page is embedded in the exe, so an open tab keeps running the OLD page after an update. Up to 1.1.1 the update flow only re-rendered the status (a friend updated to 1.1.1 and still saw the 1.1.0 bot panel, 23/12). From 1.1.2 `render()` reloads the page whenever `status.version` differs from the version the page first saw. A page from 1.1.1 or older still needs one manual F5 after updating.

## Releasing (the director's rule, 23/12)
When the director says **"push"** for this repo it means the whole thing, like DFlow: commit, push `main`, and publish a new version that every install picks up with its "Cập nhật ngay" button. Steps:
1. Bump `version` in `Cargo.toml`, the `noti-youtube` entry in `Cargo.lock` and `dev/linux/Cargo.toml` (same number), and add a `## <version>` section to `CHANGELOG.md` (Vietnamese, for users: it becomes the release notes shown in the app).
2. Commit, `git push origin main`, then `git tag v<version> && git push origin v<version>` (push that one tag, never `--tags`).
3. `.github/workflows/release.yml` (windows-latest, GNU toolchain) runs the tests, `packaging\package.ps1`, starts the packaged exe and asks it its version, then `gh release create` with the three files of `dist\release\`. Watch it: `GH_TOKEN=$(gh auth token -u hoangduytn1703) gh run watch -R hoangduytn1703/noti-youtube`. It is done only when the release shows on GitHub with `NotiYouTube.exe` + `.sha256`.
4. If the build fails before publishing: fix, commit, push, and move the tag (`git tag -f v<version> && git push -f origin v<version>`); nobody has that version yet. Never move a tag that was published: bump the version instead.
No Windows machine is needed. "Run workflow" by hand builds and tests without publishing.

## Commands
On Linux (no Windows build possible there): `cd dev/linux && cargo test` / `cargo run`; Rust is installed per user in `~/.cargo` on the office machine (not on PATH: `export PATH=$HOME/.cargo/bin:$PATH`).
On Windows: `cargo test`, `cargo run` (debug, console), `cargo build --release`, `powershell -ExecutionPolicy Bypass -File packaging\package.ps1`.
