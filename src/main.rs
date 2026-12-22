// Noti YouTube: a Windows tray app that sends a Zalo Bot message when a followed YouTube
// channel uploads a new video. The UI is a local web page on http://localhost:4730.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod feed;
mod icon;
mod model;
mod net;
mod server;
mod store;
mod update;
mod win;

use app::App;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;
use store::{Store, log};
use tray_icon::menu::{Menu, MenuEvent, MenuEventHandler, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, TranslateMessage, WM_QUIT};

const DEFAULT_PORT: u16 = 4730;
const APP_TITLE: &str = "Noti YouTube";

/// 4730, or NOTIYT_PORT when set (development and tests).
fn port() -> u16 {
    std::env::var("NOTIYT_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT)
}

/// Is the program already listening on the port this app (and not something else)?
fn existing_instance_answers(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(2)) else { return false };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let request = format!("GET /api/ping HTTP/1.1\r\nHost: localhost:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut response = String::new();
    let _ = stream.take(64 * 1024).read_to_string(&mut response);
    response.contains("noti-youtube")
}

/// Delete the exe left by a previous update (it may still be closing for a few seconds).
fn remove_old_exe_later() {
    let Ok(exe) = std::env::current_exe() else { return };
    let old = update::old_exe_path(&exe);
    if !old.exists() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..30 {
            if std::fs::remove_file(&old).is_ok() || !old.exists() {
                log("Đã xoá bản cũ sau khi cập nhật.");
                return;
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

fn main() {
    // Sharp tray menu on high-DPI screens (no manifest: MinGW links its own default one).
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let background = std::env::args().any(|a| a == "--background");
    let after_update = std::env::args().any(|a| a == "--updated");
    let port = port();
    let url = format!("http://localhost:{port}");

    // One instance only: the web port doubles as the lock. Right after an update the old
    // process is still closing, so wait up to 20 s for it to free the port.
    let mut bound = tiny_http::Server::http(("127.0.0.1", port));
    if after_update {
        for _ in 0..80 {
            if bound.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
            bound = tiny_http::Server::http(("127.0.0.1", port));
        }
    }
    let server = match bound {
        Ok(s) => s,
        Err(_) => {
            if existing_instance_answers(port) {
                if !background {
                    win::open_url(&url);
                }
            } else {
                win::message_box(
                    APP_TITLE,
                    &format!("Cổng {port} đang bị một chương trình khác dùng, nên Noti YouTube không mở được.\n\nTắt chương trình đó rồi mở lại Noti YouTube."),
                );
            }
            return;
        }
    };

    let store = match Store::new(Store::default_dir()) {
        Ok(s) => s,
        Err(e) => {
            win::message_box(APP_TITLE, &format!("Không tạo được thư mục dữ liệu: {e}"));
            return;
        }
    };
    store.init_log();
    let app = match App::load(store) {
        Ok(a) => Arc::new(a),
        Err(e) => {
            win::message_box(APP_TITLE, &e);
            return;
        }
    };
    log(&format!("Khởi động {APP_TITLE} {} tại {url}, dữ liệu ở {}", env!("CARGO_PKG_VERSION"), app.store_dir()));
    remove_old_exe_later();

    {
        let app = app.clone();
        std::thread::spawn(move || server::serve(server, app, port));
    }
    {
        let app = app.clone();
        std::thread::spawn(move || app.run_scheduler());
    }
    {
        let app = app.clone();
        std::thread::spawn(move || app.run_update_checks());
    }

    // Tray icon + menu on the main thread, driven by a plain Win32 message loop.
    let main_thread = unsafe { GetCurrentThreadId() };
    win::set_main_thread();
    let open_item = MenuItem::new("Mở giao diện", true, None);
    let check_item = MenuItem::new("Kiểm tra ngay", true, None);
    let quit_item = MenuItem::new("Thoát", true, None);
    let menu = Menu::new();
    let built = menu.append_items(&[&open_item, &check_item, &PredefinedMenuItem::separator(), &quit_item]);
    let icon = Icon::from_rgba(icon::rgba(32), 32, 32);
    let tray = match (built, icon) {
        (Ok(()), Ok(icon)) => TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_tooltip(format!("{APP_TITLE}: theo dõi {} kênh", app.tracked_count()))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string()),
        (Err(e), _) => Err(e.to_string()),
        (_, Err(e)) => Err(e.to_string()),
    };
    let _tray = match tray {
        Ok(t) => Some(t),
        Err(e) => {
            // Still usable without a tray icon: the UI and checks keep running.
            log(&format!("Không tạo được icon khay hệ thống: {e}"));
            None
        }
    };

    {
        let (open_id, check_id, quit_id) = (open_item.id().clone(), check_item.id().clone(), quit_item.id().clone());
        let (app, url) = (app.clone(), url.clone());
        let handler: MenuEventHandler = Arc::new(move |event: MenuEvent| {
            if event.id == open_id {
                win::open_url(&url);
            } else if event.id == check_id {
                let app = app.clone();
                std::thread::spawn(move || {
                    app.check_all();
                });
            } else if event.id == quit_id {
                unsafe { PostThreadMessageW(main_thread, WM_QUIT, 0, 0) };
            }
        });
        MenuEvent::set_event_handler(Some(handler));
    }
    {
        let url = url.clone();
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                win::open_url(&url);
            }
        }));
    }

    if !background {
        win::open_url(&url);
    }

    // SAFETY: standard message loop on the thread that owns the tray window.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    log("Thoát theo yêu cầu.");
    app.shutdown();
    drop(_tray);
    std::process::exit(0);
}
