//! The real noti-youtube core (app, server, scheduler) on Linux, without the tray icon.
//! `win.rs` here stands in for the Windows-only module: tokens are NOT encrypted (base64 only),
//! no autostart, no self-update. Run from this directory:
//!   NOTIYT_DATA_DIR=/some/dir cargo run        (web UI on http://localhost:4730, NOTIYT_PORT to change)
//!   cargo test                                  (every test except the Windows-only ones in src/win.rs)
#![allow(dead_code)]
#[path = "../../../src/app.rs"]
mod app;
#[path = "../../../src/feed.rs"]
mod feed;
#[path = "../../../src/model.rs"]
mod model;
#[path = "../../../src/net.rs"]
mod net;
#[path = "../../../src/server.rs"]
mod server;
#[path = "../../../src/store.rs"]
mod store;
#[path = "../../../src/update.rs"]
mod update;
mod win;

use std::sync::Arc;

fn main() {
    let port: u16 = std::env::var("NOTIYT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(4730);
    let server = tiny_http::Server::http(("127.0.0.1", port)).expect("port is in use");
    let store = store::Store::new(store::Store::default_dir()).expect("data dir");
    store.init_log();
    let app = Arc::new(app::App::load(store).expect("load"));
    println!("Noti YouTube (lõi thật, bản Linux) http://localhost:{port} - dữ liệu ở {}", app.store_dir());
    {
        let app = app.clone();
        std::thread::spawn(move || app.run_scheduler());
    }
    server::serve(server, app, port);
}
