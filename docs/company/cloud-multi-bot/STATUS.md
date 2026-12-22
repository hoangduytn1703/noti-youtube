# STATUS: cloud-multi-bot

Task (director, 22/12/2026): (1) add many channels at once, (2) multiple Zalo bots, (3) originally GitHub + Vercel 24/7.
**Direction change (22/12):** director chose to run locally and package a Windows tool (Go or Rust, no Electron) to share with friends. Rust chosen (installed; Go was not). Director said "làm luôn" → run through to G4 without intermediate gates.

## Phase
- [x] 1 Discovery: `01-brief.md` (cloud version, kept as history)
- [x] 2 Product: `02-prd.md` (Windows tool)
- [x] 3 Design + plan: `03-design.md`, `04-plan.md`
- [x] 4 Build: Rust app at repo root; Node version moved to `legacy/node/`
- [x] 5 Verify: `05-verify.md`
- [x] 6 Review + security: **skipped by the director** (see `06-review.md`); getUpdates "Request timeout" fix built but not re-tested
- [x] 7 Ship: G4 approved (public repo, delete legacy, public release); see `07-ship.md`
- [x] 8 Handoff: README.md, CLAUDE.md, packaging/HUONG-DAN.txt, D:\codes\CLAUDE.md updated

## Decisions
- Runtime: local Windows tray app, Rust, `tiny_http` + `ureq` + `tray-icon`; UI = local web page on 127.0.0.1:4730 (same port as the Node version; run only one).
- Data: `%APPDATA%\NotiYouTube`; tokens with Windows DPAPI.
- Multi-bot: per-channel `botIds`, null = all bots.
- Instabox free plan rejected (auto-pause after 30 idle min, capped runs); Vercel plan dropped.

## Running
- The director's real instance: `dist\NotiYouTube.exe --background` (started detached with Start-Process, survives the session), data in `%APPDATA%\NotiYouTube`, bot "Bot chính" (token from video-autopilot, DPAPI) with the director's chat id, **no channels yet**, autostart **off**. While it runs, `dist\NotiYouTube.exe` is locked: quit it from the tray before re-running `package.ps1`.
- Test instances were stopped; autostart registry value was set and removed during testing (verified removed).

## Done (G4, 22/12)
- Public repo https://github.com/hoangduytn1703/noti-youtube, release v1.0.0 with the zip; `legacy/node` deleted.

## After v1.0.0 (22/12)
- 1.0.1: feed URL cache-busting (YouTube served stale RSS). Not released separately.
- 1.1.0: in-app self-update from GitHub Releases (+ `spawn_detached` fix for inherited sockets). 24 tests; e2e update test against a fake release server (bad SHA refused, good SHA swaps + restarts, `.old.exe` removed). The director's instance runs 1.1.0. Released 22/12: https://github.com/hoangduytn1703/noti-youtube/releases/tag/v1.1.0 (zip + NotiYouTube.exe + .sha256; the anonymous GitHub API caches "latest" for 60 s). The first real self-update can only be exercised by a release after 1.1.0.

## Possible next steps (not requested)
- Independent code/security review of `src/` (skipped by the director).
- Re-run `cargo test` after the getUpdates "Request timeout" fix.
- Code signing to avoid the SmartScreen warning.
