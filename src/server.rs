//! Local web UI + JSON API on 127.0.0.1 (tiny_http, one thread per request).

use crate::app::{Res, SettingsChange, SharedApp, UserError};
use serde_json::{Value, json};
use std::io::{Cursor, Read};
use tiny_http::{Header, Method, Request, Response, Server};

const INDEX_HTML: &str = include_str!("../ui/index.html");
const MAX_BODY: u64 = 256 * 1024;
const CSP: &str = "default-src 'self'; img-src 'self' https://i.ytimg.com data:; style-src 'self' 'unsafe-inline'; \
script-src 'self' 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

type Resp = Response<Cursor<Vec<u8>>>;

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("static header")
}

fn json_resp(status: u16, body: &Value) -> Resp {
    Response::from_data(body.to_string().into_bytes())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Cache-Control", "no-store"))
        .with_header(header("X-Content-Type-Options", "nosniff"))
}

fn error_resp(status: u16, message: &str) -> Resp {
    json_resp(status, &json!({ "error": message }))
}

fn get_header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.headers()
        .iter()
        .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(name))
        .map(|h| h.value.as_str())
}

fn read_json(req: &mut Request) -> Result<Value, UserError> {
    // Requiring JSON forces a CORS preflight for cross-site calls, which this server never grants.
    let is_json = get_header(req, "Content-Type").is_some_and(|v| v.to_ascii_lowercase().starts_with("application/json"));
    if !is_json {
        return Err("Yêu cầu phải gửi dạng JSON.".into());
    }
    let mut buf = Vec::new();
    req.as_reader().take(MAX_BODY + 1).read_to_end(&mut buf).map_err(|_| UserError("Không đọc được dữ liệu gửi lên.".into()))?;
    if buf.len() as u64 > MAX_BODY {
        return Err("Dữ liệu gửi lên quá lớn.".into());
    }
    if buf.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    serde_json::from_slice(&buf).map_err(|_| UserError("Dữ liệu gửi lên không phải JSON hợp lệ.".into()))
}

fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(items)) => items.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(),
        Some(Value::String(s)) => vec![s.clone()],
        _ => Vec::new(),
    }
}

pub fn serve(server: Server, app: SharedApp, port: u16) {
    let hosts = [format!("localhost:{port}"), format!("127.0.0.1:{port}")];
    for request in server.incoming_requests() {
        let app = app.clone();
        let hosts = hosts.clone();
        std::thread::spawn(move || {
            let mut request = request;
            let response = route(&mut request, &app, &hosts);
            let _ = request.respond(response);
        });
    }
}

fn route(req: &mut Request, app: &SharedApp, hosts: &[String; 2]) -> Resp {
    // Host check blocks DNS rebinding; Origin check blocks other websites calling the API.
    if !get_header(req, "Host").is_some_and(|h| hosts.iter().any(|x| x == h)) {
        return error_resp(403, "Host không được phép.");
    }
    let method = req.method().clone();
    let is_read = matches!(method, Method::Get | Method::Head);
    if !is_read {
        if let Some(origin) = get_header(req, "Origin") {
            if !hosts.iter().any(|h| origin == format!("http://{h}")) {
                return error_resp(403, "Nguồn gọi không được phép.");
            }
        }
    }
    let path = req.url().split(['?', '#']).next().unwrap_or("/").to_string();
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

    let result: Result<Resp, UserError> = (|| {
        Ok(match (&method, segments.as_slice()) {
            (Method::Get | Method::Head, [""] | ["index.html"]) => Response::from_data(INDEX_HTML.as_bytes().to_vec())
                .with_header(header("Content-Type", "text/html; charset=utf-8"))
                .with_header(header("Cache-Control", "no-store"))
                .with_header(header("Content-Security-Policy", CSP))
                .with_header(header("X-Content-Type-Options", "nosniff"))
                .with_header(header("Referrer-Policy", "no-referrer")),
            (Method::Get, ["api", "ping"]) => json_resp(200, &json!({ "app": "noti-youtube" })),
            (Method::Get, ["api", "status"]) => json_resp(200, &app.snapshot()),

            (Method::Post, ["api", "channels"]) => {
                let body = read_json(req)?;
                let results = app.add_channels(&strings(body.get("inputs")))?;
                json_resp(200, &json!({ "results": results, "status": app.snapshot() }))
            }
            (Method::Patch, ["api", "channels", id]) => {
                let body = read_json(req)?;
                let enabled = match body.get("enabled") {
                    None => None,
                    Some(Value::Bool(b)) => Some(*b),
                    Some(_) => return Err("Giá trị bật/tắt không hợp lệ.".into()),
                };
                let bot_ids = match body.get("botIds") {
                    None => None,
                    Some(Value::Null) => Some(None),
                    Some(Value::Array(_)) => Some(Some(strings(body.get("botIds")))),
                    Some(_) => return Err("Danh sách bot không hợp lệ.".into()),
                };
                app.update_channel(id, enabled, bot_ids)?;
                json_resp(200, &json!({ "status": app.snapshot() }))
            }
            (Method::Delete, ["api", "channels", id]) => {
                app.remove_channel(id)?;
                json_resp(200, &json!({ "status": app.snapshot() }))
            }

            (Method::Post, ["api", "bots"]) => {
                let body = read_json(req)?;
                let name = body.get("name").and_then(Value::as_str).unwrap_or("");
                let token = body.get("token").and_then(Value::as_str).unwrap_or("");
                let id = app.add_bot(name, token, &strings(body.get("chatIds")))?;
                json_resp(200, &json!({ "id": id, "status": app.snapshot() }))
            }
            (Method::Patch, ["api", "bots", id]) => {
                let body = read_json(req)?;
                let chat_ids = body.get("chatIds").map(|_| strings(body.get("chatIds")));
                app.update_bot(
                    id,
                    body.get("name").and_then(Value::as_str),
                    body.get("token").and_then(Value::as_str),
                    chat_ids.as_deref(),
                )?;
                json_resp(200, &json!({ "status": app.snapshot() }))
            }
            (Method::Delete, ["api", "bots", id]) => {
                app.remove_bot(id)?;
                json_resp(200, &json!({ "status": app.snapshot() }))
            }
            (Method::Post, ["api", "bots", id, "test"]) => {
                read_json(req)?;
                json_resp(200, &json!({ "results": app.test_bot(id)? }))
            }
            (Method::Post, ["api", "bots", id, "updates"]) => {
                read_json(req)?;
                json_resp(200, &json!({ "chats": app.bot_updates(id)? }))
            }

            (Method::Put, ["api", "settings"]) => {
                let body = read_json(req)?;
                let whole = |key: &str, what: &str| -> Res<Option<u32>> {
                    match body.get(key) {
                        None => Ok(None),
                        Some(v) => v
                            .as_u64()
                            .and_then(|n| u32::try_from(n).ok())
                            .map(Some)
                            .ok_or_else(|| UserError(format!("{what} phải là số nguyên."))),
                    }
                };
                app.update_settings(SettingsChange {
                    interval_min: whole("intervalMin", "Số phút")?,
                    skip_shorts: body.get("skipShorts").and_then(Value::as_bool),
                    autostart: body.get("autostart").and_then(Value::as_bool),
                    history_page_size: whole("historyPageSize", "Số thông báo mỗi trang")?,
                    hide_bots: body.get("hideBots").and_then(Value::as_bool),
                })?;
                json_resp(200, &json!({ "status": app.snapshot() }))
            }
            (Method::Post, ["api", "update", "check"]) => {
                read_json(req)?;
                app.check_update()?;
                json_resp(200, &json!({ "status": app.snapshot() }))
            }
            (Method::Post, ["api", "update", "install"]) => {
                read_json(req)?;
                let version = app.install_update()?;
                json_resp(200, &json!({ "version": version, "restarting": true }))
            }
            (Method::Post, ["api", "check"]) => {
                read_json(req)?;
                let sent = app.check_all();
                json_resp(200, &json!({ "sent": sent, "status": app.snapshot() }))
            }
            _ => error_resp(404, "Không có đường dẫn này."),
        })
    })();

    result.unwrap_or_else(|e| error_resp(400, &e.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::store::Store;
    use std::io::Write;
    use std::net::TcpStream;
    use std::sync::Arc;

    /// Raw HTTP so the test controls Host/Origin exactly. Returns (status, body).
    fn http(port: u16, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let mut req = format!("{method} {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers {
            req.push_str(&format!("{k}: {v}\r\n"));
        }
        req.push_str("\r\n");
        req.push_str(body);
        stream.write_all(req.as_bytes()).unwrap();
        // Bytes, not a String: the page is long enough to be sent chunked, and a chunk may end in the
        // middle of a Vietnamese letter (it did on Windows, where the checked-out page has CRLF lines).
        let mut resp = Vec::new();
        stream.read_to_end(&mut resp).unwrap();
        let split = resp.windows(4).position(|w| w == b"\r\n\r\n").expect("no end of headers");
        let head = String::from_utf8(resp[..split].to_vec()).unwrap();
        let status = head[9..12].parse().unwrap();
        let mut body = &resp[split + 4..];
        let mut text = Vec::new();
        if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
            loop {
                let line = body.windows(2).position(|w| w == b"\r\n").expect("no chunk size");
                let size = usize::from_str_radix(std::str::from_utf8(&body[..line]).unwrap().trim(), 16).unwrap();
                if size == 0 {
                    break;
                }
                text.extend_from_slice(&body[line + 2..line + 2 + size]);
                body = &body[line + 2 + size + 2..];
            }
        } else {
            text.extend_from_slice(body);
        }
        (status, String::from_utf8(text).unwrap_or_else(|_| panic!("{method} {path}: the body is not UTF-8")))
    }

    #[test]
    fn api_guards_and_no_token_leak() {
        let dir = std::env::temp_dir().join(format!("notiyt-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let secret = "1234567890:super-secret-token";
        let config = json!({
            "bots": [{ "id": "b1", "name": "Bot A", "token": crate::win::protect(secret).unwrap(), "chatIds": ["abc"] }],
            "channels": [], "intervalMin": 5, "skipShorts": false
        });
        std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        let app = Arc::new(App::load(Store::new(dir.clone()).unwrap()).unwrap());
        let server = Server::http("127.0.0.1:0").unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        std::thread::spawn(move || serve(server, app, port));
        let host = format!("localhost:{port}");
        let me = format!("http://{host}");
        let json_h = ("Content-Type", "application/json");

        let (s, body) = http(port, "GET", "/api/status", &[("Host", &host)], "");
        assert_eq!(s, 200);
        assert!(!body.contains("super-secret"), "token must never reach the browser");
        assert!(body.contains("1234…ken"));

        let (s, body) = http(port, "GET", "/", &[("Host", &host)], "");
        assert_eq!(s, 200);
        assert!(body.contains("Noti YouTube"));
        assert!(body.contains("Kênh đang theo dõi") && body.trim_end().ends_with("</html>"), "the whole page arrives intact");

        // Foreign Host (DNS rebinding), foreign Origin, non-JSON body.
        assert_eq!(http(port, "GET", "/api/status", &[("Host", "evil.example")], "").0, 403);
        assert_eq!(http(port, "POST", "/api/check", &[("Host", &host), json_h, ("Origin", "https://evil.example")], "{}").0, 403);
        assert_eq!(http(port, "POST", "/api/check", &[("Host", &host), ("Content-Type", "text/plain")], "{}").0, 400);
        assert_eq!(http(port, "GET", "/api/nope", &[("Host", &host)], "").0, 404);

        // Settings validation and a same-origin write.
        let (s, body) = http(port, "PUT", "/api/settings", &[("Host", &host), json_h, ("Origin", &me)], r#"{"intervalMin":0}"#);
        assert_eq!(s, 400);
        assert!(body.contains("1 đến 1440"));
        let (s, _) = http(port, "PUT", "/api/settings", &[("Host", &host), json_h, ("Origin", &me)], r#"{"intervalMin":7,"skipShorts":true}"#);
        assert_eq!(s, 200);
        let saved: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
        assert_eq!(saved["intervalMin"], 7);
        assert_eq!(saved["skipShorts"], true);
        assert_eq!(saved["historyPageSize"], 10, "a field that was not sent keeps its value");
        let put = |body: &str| http(port, "PUT", "/api/settings", &[("Host", &host), json_h, ("Origin", &me)], body);
        let (s, body) = put(r#"{"historyPageSize":500}"#);
        assert_eq!(s, 400);
        assert!(body.contains("5 đến 50"));
        let (s, body) = put(r#"{"historyPageSize":20,"hideBots":true}"#);
        assert_eq!(s, 200);
        let status: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(status["status"]["settings"]["historyPageSize"], 20);
        assert_eq!(status["status"]["settings"]["hideBots"], true);
        assert_eq!(status["status"]["settings"]["intervalMin"], 7);
        assert!(saved["bots"][0]["token"].as_str().unwrap().starts_with("dpapi:"), "token stays encrypted on disk");

        // Validation errors are 400s with a message.
        assert_eq!(http(port, "POST", "/api/channels", &[("Host", &host), json_h], r#"{"inputs":["  "]}"#).0, 400);
        assert_eq!(http(port, "DELETE", "/api/channels/UCBR8-60-B28hp2BmDPdntcQ", &[("Host", &host)], "").0, 400);
        assert_eq!(http(port, "POST", "/api/bots", &[("Host", &host), json_h], r#"{"token":"bad token"}"#).0, 400);
        let (s, body) = http(port, "POST", "/api/bots", &[("Host", &host), json_h], &format!(r#"{{"token":"{secret}"}}"#));
        assert_eq!(s, 400);
        assert!(body.contains("Bot A"), "duplicate token is refused before calling Zalo");
        assert_eq!(http(port, "POST", "/api/bots/b1/test", &[("Host", &host)], "").0, 400, "writes need a JSON content type");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
