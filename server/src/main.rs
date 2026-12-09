//! RepoRoost server: the RepoRoost list as a self-hosted web app (for Docker).
//!
//! * One account, protected by a password read from a secret file (`REPOROOST_PASSWORD_FILE`).
//!   Sessions are random 256-bit cookies (HttpOnly, SameSite=Strict), kept across restarts.
//! * The GitHub token (optional) is read from `REPOROOST_TOKEN_FILE`; it never reaches the browser
//!   and is never written to projects.json.
//! * The list is `$REPOROOST_DATA/projects.json`, the same format as the Windows and Android apps.
//! * Checks run on the server (checker.rs), also on a schedule.
//!
//! Environment: REPOROOST_DATA (/data), REPOROOST_LISTEN (0.0.0.0:8080),
//! REPOROOST_PASSWORD_FILE (/run/secrets/reporoost_password), REPOROOST_TOKEN_FILE
//! (/run/secrets/github_token), TZ (local time for timestamps).

mod checker;
mod net;
mod ops;

use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_http::{Header, Method, Request, Response, Server};

const SESSION_DAYS: u64 = 30;
const MAX_BODY: usize = 6 * 1024 * 1024;
const COOKIE: &str = "rr_session";

const INDEX_HTML: &str = include_str!("../web/index.html");
const LOGIN_HTML: &str = include_str!("../web/login.html");
const APP_JS: &str = include_str!("../web/app.js");
const APP_CSS: &str = include_str!("../web/app.css");
const LOGO_PNG: &[u8] = include_bytes!("../web/logo.png");
const ICON_PNG: &[u8] = include_bytes!("../web/icon.png");

// ---------------------------------------------------------------------------
// Small helpers used by the other modules
// ---------------------------------------------------------------------------
/// Local time as projects.json stores it.
pub fn now_iso() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// "14:05" for a Unix time (local), or "" for 0.
pub fn local_hhmm(unix: i64) -> String {
    use chrono::TimeZone;
    if unix <= 0 {
        return String::new();
    }
    chrono::Local.timestamp_opt(unix, 0).single().map(|t| t.format("%H:%M").to_string()).unwrap_or_default()
}

pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, path)
}

fn unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

/// A secret file's first line, trimmed ("" if missing).
fn read_secret(path: &str) -> String {
    std::fs::read_to_string(path).map(|t| t.lines().next().unwrap_or("").trim().to_string()).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Sessions and login
// ---------------------------------------------------------------------------
struct Auth {
    password: String,
    /// session id -> expiry (Unix seconds)
    sessions: HashMap<String, u64>,
    file: PathBuf,
    fails: u32,
    last_fail: Option<Instant>,
}

static AUTH: Mutex<Option<Auth>> = Mutex::new(None);

fn auth() -> std::sync::MutexGuard<'static, Option<Auth>> {
    AUTH.lock().unwrap_or_else(|e| e.into_inner())
}

fn random_id() -> String {
    let mut b = [0u8; 32];
    getrandom::getrandom(&mut b).expect("system random number generator");
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

/// Same time whatever the input (no early exit on the first difference).
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() != b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

fn save_sessions(a: &Auth) {
    let now = unix_secs();
    let text: String = a.sessions.iter().filter(|(_, &exp)| exp > now).map(|(id, exp)| format!("{} {}\n", id, exp)).collect();
    if write_atomic(&a.file, &text).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&a.file, std::fs::Permissions::from_mode(0o600));
        }
    }
}

fn load_sessions(file: &Path) -> HashMap<String, u64> {
    let now = unix_secs();
    std::fs::read_to_string(file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let (id, exp) = l.split_once(' ')?;
            let exp: u64 = exp.trim().parse().ok()?;
            (id.len() == 64 && exp > now).then(|| (id.to_string(), exp))
        })
        .collect()
}

fn cookie_value(req: &Request, name: &str) -> Option<String> {
    req.headers().iter().filter(|h| h.field.equiv("Cookie")).flat_map(|h| h.value.as_str().split(';')).find_map(|c| {
        let (k, v) = c.trim().split_once('=')?;
        (k == name).then(|| v.to_string())
    })
}

/// The session id a request carries: the cookie (browser) or `Authorization: Bearer` (the app).
fn session_id(req: &Request) -> Option<String> {
    if let Some(id) = cookie_value(req, COOKIE) {
        return Some(id);
    }
    req.headers().iter().find(|h| h.field.equiv("Authorization")).and_then(|h| h.value.as_str().strip_prefix("Bearer ").map(|s| s.trim().to_string()))
}

/// Is the request signed in? A session in use is renewed once less than half its time is left, so
/// a browser or phone used now and then never has to sign in again.
fn signed_in(req: &Request) -> bool {
    let Some(id) = session_id(req) else { return false };
    let mut g = auth();
    let Some(a) = g.as_mut() else { return false };
    let now = unix_secs();
    let Some(exp) = a.sessions.get(&id).copied().filter(|&e| e > now) else { return false };
    if exp - now < SESSION_DAYS * 86400 / 2 {
        a.sessions.insert(id, now + SESSION_DAYS * 86400);
        save_sessions(a);
    }
    true
}

/// Check a login attempt. Ok(session id) or Err(message for the login page).
fn login(password: &str) -> Result<String, &'static str> {
    let mut g = auth();
    let a = g.as_mut().ok_or("Not ready.")?;
    if a.fails >= 5 && a.last_fail.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
        return Err("Too many wrong passwords. Wait a minute and try again.");
    }
    if !same(password, &a.password) {
        a.fails += 1;
        a.last_fail = Some(Instant::now());
        drop(g);
        std::thread::sleep(Duration::from_millis(800)); // slows guessing
        eprintln!("login: wrong password");
        return Err("Wrong password.");
    }
    a.fails = 0;
    let id = random_id();
    a.sessions.insert(id.clone(), unix_secs() + SESSION_DAYS * 86400);
    save_sessions(a);
    Ok(id)
}

fn logout(req: &Request) {
    if let Some(id) = session_id(req) {
        if let Some(a) = auth().as_mut() {
            a.sessions.remove(&id);
            save_sessions(a);
        }
    }
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------
fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).expect("valid header")
}

fn with_security<R: Read>(mut r: Response<R>) -> Response<R> {
    for (k, v) in [
        ("X-Content-Type-Options", "nosniff"),
        ("X-Frame-Options", "DENY"),
        ("Referrer-Policy", "no-referrer"),
        ("Content-Security-Policy", "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; connect-src 'self'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'"),
        ("Cache-Control", "no-store"),
    ] {
        r.add_header(header(k, v));
    }
    r
}

fn send<R: Read>(req: Request, r: Response<R>) {
    let _ = req.respond(with_security(r));
}

fn text(req: Request, status: u16, ctype: &str, body: impl Into<Vec<u8>>) {
    send(req, Response::from_data(body.into()).with_status_code(status).with_header(header("Content-Type", ctype)));
}

fn redirect(req: Request, to: &str, cookie: Option<String>) {
    let mut r = Response::empty(303).with_header(header("Location", to));
    if let Some(c) = cookie {
        r.add_header(header("Set-Cookie", &c));
    }
    send(req, r);
}

fn json_reply(req: Request, v: &Value) {
    text(req, 200, "application/json; charset=utf-8", v.to_string());
}

fn read_body(req: &mut Request) -> Option<String> {
    let mut buf = Vec::new();
    req.as_reader().take(MAX_BODY as u64 + 1).read_to_end(&mut buf).ok()?;
    if buf.len() > MAX_BODY {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn form_field(body: &str, name: &str) -> String {
    body.split('&')
        .find_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            (k == name).then(|| reporoost_core::url_unquote(&v.replace('+', " ")))
        })
        .unwrap_or_default()
}

fn handle(mut req: Request) {
    let url = req.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let method = req.method().clone();
    match (&method, path.as_str()) {
        // public: health check, login page, styles, script, images
        (Method::Get, "/healthz") => text(req, 200, "text/plain", "ok"),
        (Method::Get, "/app.css") => text(req, 200, "text/css; charset=utf-8", APP_CSS),
        (Method::Get, "/logo.png") => text(req, 200, "image/png", LOGO_PNG),
        (Method::Get, "/icon.png") => text(req, 200, "image/png", ICON_PNG),
        (Method::Get, "/login") => {
            if signed_in(&req) {
                return redirect(req, "/", None);
            }
            let msg = match url.split_once("e=").map(|x| x.1) {
                Some("1") => "Wrong password.",
                Some("2") => "Too many wrong passwords. Wait a minute and try again.",
                _ => "",
            };
            text(req, 200, "text/html; charset=utf-8", LOGIN_HTML.replace("{{MESSAGE}}", msg));
        }
        (Method::Post, "/login") => {
            let body = read_body(&mut req).unwrap_or_default();
            match login(&form_field(&body, "password")) {
                Ok(id) => {
                    let c = format!("{}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}", COOKIE, id, SESSION_DAYS * 86400);
                    redirect(req, "/", Some(c));
                }
                Err(m) if m.starts_with("Too many") => redirect(req, "/login?e=2", None),
                Err(_) => redirect(req, "/login?e=1", None),
            }
        }
        // the Android app signs in with JSON and keeps the session id (sent as Bearer)
        (Method::Post, "/api/login") => {
            let ours = req.headers().iter().any(|h| h.field.equiv("X-RepoRoost") && h.value.as_str() == "1");
            let body = read_body(&mut req).unwrap_or_default();
            let args: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let reply = if !ours {
                serde_json::json!({ "ok": false, "message": "Forbidden." })
            } else {
                match login(args.get("password").and_then(|v| v.as_str()).unwrap_or("")) {
                    Ok(id) => serde_json::json!({ "ok": true, "token": id, "version": env!("CARGO_PKG_VERSION"), "days": SESSION_DAYS }),
                    Err(m) => serde_json::json!({ "ok": false, "message": m }),
                }
            };
            json_reply(req, &reply);
        }
        (Method::Post, "/api/logout") if signed_in(&req) => {
            logout(&req);
            json_reply(req, &serde_json::json!({ "ok": true }));
        }
        _ if !signed_in(&req) => {
            if path.starts_with("/api/") {
                text(req, 401, "application/json", r#"{"ok":false,"message":"Signed out. Reload the page to sign in again.","signedOut":true}"#);
            } else {
                redirect(req, "/login", None);
            }
        }
        // signed in
        (Method::Post, "/logout") => {
            logout(&req);
            redirect(req, "/login", Some(format!("{}=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0", COOKIE)));
        }
        (Method::Get, "/") => text(req, 200, "text/html; charset=utf-8", INDEX_HTML),
        (Method::Get, "/app.js") => text(req, 200, "text/javascript; charset=utf-8", APP_JS),
        (Method::Get, "/export") => match ops::export_text() {
            Ok((t, _)) => {
                let name = format!("reporoost-export-{}.json", &now_iso()[..10]);
                let r = Response::from_data(t.into_bytes())
                    .with_header(header("Content-Type", "application/json; charset=utf-8"))
                    .with_header(header("Content-Disposition", &format!("attachment; filename=\"{}\"", name)));
                send(req, r);
            }
            Err(e) => text(req, 400, "text/plain; charset=utf-8", e),
        },
        (Method::Post, p) if p.starts_with("/api/") => {
            // only the page's own script sends this header (a cross-site form cannot)
            let ours = req.headers().iter().any(|h| h.field.equiv("X-RepoRoost") && h.value.as_str() == "1");
            if !ours {
                return text(req, 403, "application/json", r#"{"ok":false,"message":"Forbidden."}"#);
            }
            let op = p.trim_start_matches("/api/").to_string();
            let body = match read_body(&mut req) {
                Some(b) => b,
                None => return text(req, 413, "application/json", r#"{"ok":false,"message":"Too large."}"#),
            };
            let args: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            json_reply(req, &ops::dispatch(&op, &args));
        }
        _ => text(req, 404, "text/plain", "Not found"),
    }
}

/// `reporoost-server --health`: ask the running server for /healthz (Docker's HEALTHCHECK; the
/// image has no curl). Exit 0 when it answers "ok".
fn health(listen: &str) -> ! {
    let port = listen.rsplit(':').next().unwrap_or("8080");
    let ok = ureq::get(&format!("http://127.0.0.1:{}/healthz", port))
        .timeout(Duration::from_secs(5))
        .call()
        .ok()
        .and_then(|r| r.into_string().ok())
        .is_some_and(|b| b.trim() == "ok");
    std::process::exit(if ok { 0 } else { 1 })
}

fn main() {
    let data_dir = PathBuf::from(env_or("REPOROOST_DATA", "/data"));
    let listen = env_or("REPOROOST_LISTEN", "0.0.0.0:8080");
    if std::env::args().nth(1).as_deref() == Some("--health") {
        health(&listen);
    }
    let pw_file = env_or("REPOROOST_PASSWORD_FILE", "/run/secrets/reporoost_password");
    let token_file = env_or("REPOROOST_TOKEN_FILE", "/run/secrets/github_token");

    let password = read_secret(&pw_file);
    if password.chars().count() < 8 {
        eprintln!("RepoRoost server: the password file {} is missing or shorter than 8 characters. Refusing to start without a login.", pw_file);
        std::process::exit(2);
    }
    if let Err(e) = std::fs::create_dir_all(&data_dir) {
        eprintln!("RepoRoost server: cannot create the data folder {}: {}", data_dir.display(), e);
        std::process::exit(2);
    }
    let token = read_secret(&token_file);
    let msg = ops::open(data_dir.join("projects.json"), token.clone());
    if !msg.is_empty() {
        eprintln!("{}", msg);
    }
    let sessions_file = data_dir.join("sessions");
    *auth() = Some(Auth { password, sessions: load_sessions(&sessions_file), file: sessions_file, fails: 0, last_fail: None });

    let count = ops::lock().as_ref().map_or(0, |st| st.data.projects.len());
    println!(
        "RepoRoost server {} (core {}): {} projects in {}; GitHub token: {}; listening on http://{}",
        env!("CARGO_PKG_VERSION"),
        reporoost_core::APP_VERSION,
        count,
        data_dir.display(),
        if token.is_empty() { "none (60 API calls an hour; feeds are used)" } else { "yes" },
        listen
    );
    let server = match Server::http(&listen) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("RepoRoost server: cannot listen on {}: {}", listen, e);
            std::process::exit(2);
        }
    };
    std::thread::spawn(checker::scheduler);
    for req in server.incoming_requests() {
        std::thread::spawn(move || handle(req));
    }
}
