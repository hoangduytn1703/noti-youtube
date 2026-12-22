# noti-youtube

Windows tray app (Rust, single exe `NotiYouTube.exe`): polls YouTube channel RSS feeds and sends a Zalo Bot message (channel, title, URL) for each new upload. Several channels and several Zalo bots; each channel picks its bots (default: all).
Local web UI + JSON API on **http://localhost:4730** (fixed port, bound to 127.0.0.1; the port is also the single-instance lock). UI text is Vietnamese; user guide `README.md` + `packaging/HUONG-DAN.txt`.
Repo: **public** `git@github.com:hoangduytn1703/noti-youtube.git` (public by the director's choice, so friends can download releases). Never commit tokens, chat ids or data files. Releases on GitHub carry `dist\NotiYouTube-<version>-windows-x64.zip`.
Process docs: `docs/company/cloud-multi-bot/` (the cloud/Vercel plan was dropped on 22/12; the director chose a local Windows tool).

## Layout
- `src/main.rs`: entry. Single instance (bind 4730, else ping `/api/ping` and open the browser), tray icon (`tray-icon` 0.27 + plain Win32 message loop; menu events via `MenuEvent::set_event_handler` taking an `Arc`), threads for the server and the scheduler. `windows_subsystem = "windows"` only in release.
- `src/app.rs`: `App` = config/state in a `Mutex`, the periodic check (`run_scheduler`, `check_all`), and every operation the UI calls. Network calls never hold the data lock. `persist()` takes `save_lock` before copying so the newest snapshot is written last.
- `src/server.rs`: `tiny_http`, one thread per request. Guards: Host must be `localhost:4730`/`127.0.0.1:4730`; writes need `Content-Type: application/json` and a same-origin `Origin` if present. Serves `ui/index.html` (embedded with `include_str!`) with a CSP. Has an HTTP test with raw TCP.
- `src/net.rs`: `ureq` 3 agents (YouTube 25 s, Zalo 45 s; `http_status_as_error(false)`). Error texts never include the token or URL.
- `src/feed.rs`: pure helpers + most unit tests (feed parsing, channel input parsing, diffing, message text).
- `src/model.rs`: `Config` / `State` serde types (camelCase, tolerant of old files) and `sanitize()`.
- `src/store.rs`: files in `%APPDATA%\NotiYouTube` (override with env `NOTIYT_DATA_DIR` for dev/tests), atomic writes, `app.log` (rotated at 1 MB).
- `src/win.rs`: DPAPI (`dpapi:<base64>`; plain values are read as-is), HKCU Run value `NotiYouTube` = `"<exe>" --background`, `ShellExecuteW`, `MessageBoxW`, local time.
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

## Gotchas
- The director's own instance runs from `dist\NotiYouTube.exe`, which is then locked: quit it from the tray before `package.ps1`.
- MinGW always links its own `default-manifest.o`; do not add another manifest in `build.rs` (".rsrc merge failure"). DPI awareness is set at runtime (`SetProcessDpiAwarenessContext`).
- Zalo `getUpdates` (the "Lấy chat ID" button) steals updates from any other program long-polling the same bot (the director's bot is shared with `flow-AI/video-autopilot`).
- The exe is unsigned: SmartScreen warns on first run.

## Commands
`cargo test`, `cargo run` (debug, console), `cargo build --release`, `powershell -ExecutionPolicy Bypass -File packaging\package.ps1`.
