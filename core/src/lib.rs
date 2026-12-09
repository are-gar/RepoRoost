//! Core logic of RepoRoost: no Windows code in here, so it can be unit-tested anywhere.
//!
//! A port of the Python v1.1.1 logic: repo parsing, release lookup (feed first, API as fallback),
//! update detection, safe import/export, sorting and status text. `projects.json` stays compatible
//! with the Python version.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::fmt;

mod tags;
pub use tags::*;
mod rules;
pub use rules::*;
mod dupes;
pub use dupes::*;
mod tabs;
pub use tabs::*;
mod cache;
pub use cache::*;
mod check;
pub use check::*;
mod notes;
pub use notes::*;

pub const APP_NAME: &str = "RepoRoost";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO_URL: &str = "https://github.com/are-gar/RepoRoost";
pub const NO_DESCRIPTION: &str = "No description, website, or topics provided.";
pub const MAX_PROJECTS: usize = 2000;
/// Pages of 100 read from the starred list (so at most 5000 stars).
pub const MAX_STAR_PAGES: usize = 50;
pub const MAX_IMPORT_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_CUSTOM_NAME: usize = 80;
/// Sort orders that can be saved. "manual" = the list's own order, as rearranged by dragging (Android).
pub const SORTABLE: [&str; 7] = ["name", "repo", "source", "published", "status", "tags", "manual"];
/// At most this many tags per project, each at most MAX_TAG_LEN characters.
pub const MAX_TAGS: usize = 20;
pub const MAX_TAG_LEN: usize = 30;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, PartialEq)]
pub enum GitHubError {
    NotFound(String),
    RateLimit(String),
    /// The server could not be reached at all (DNS, refused, timeout, certificate).
    Network(String),
    /// The project exists but has no official release (only tags, or nothing).
    NoReleases(String),
    Other(String),
}

impl GitHubError {
    pub fn not_found() -> Self {
        GitHubError::NotFound("Not found (wrong name, or a private repository).".into())
    }
    /// What a check says when a project that was added earlier can no longer be found.
    pub fn not_found_check() -> Self {
        GitHubError::NotFound(NOT_FOUND_CHECK.into())
    }
    /// Short text for a 5xx answer (also the 52x codes Cloudflare uses).
    pub fn server_down(code: u32) -> Self {
        GitHubError::Other(format!("Server down (HTTP {}). Try later.", code))
    }
}

pub const NOT_FOUND_CHECK: &str = "Not found (deleted or private).";

impl fmt::Display for GitHubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitHubError::NotFound(m)
            | GitHubError::RateLimit(m)
            | GitHubError::Network(m)
            | GitHubError::NoReleases(m)
            | GitHubError::Other(m) => f.write_str(m),
        }
    }
}

/// What the program needs from the network. The Windows build implements this with WinHTTP.
pub trait Net {
    /// GET https://api.github.com{path}; parsed JSON.
    fn api_get(&self, path: &str, token: &str) -> Result<Value, GitHubError>;
    /// GET the public releases.atom feed of owner/repo; the body as text.
    fn feed_get(&self, owner: &str, repo: &str) -> Result<String, GitHubError>;
    /// GET a public JSON document from any host (GitLab, Gitea / Forgejo, ...); no credentials are sent.
    fn http_json(&self, url: &str) -> Result<Value, GitHubError>;
    /// API calls left this hour, as reported by the last API response.
    fn rate_remaining(&self) -> Option<i64>;
    /// Send a bodiless `method` request (PUT, DELETE) to https://api.github.com{path} with the
    /// token; the HTTP status. Only used to star and unstar repositories.
    fn api_send(&self, method: &str, path: &str, token: &str) -> Result<u32, GitHubError> {
        let _ = (method, path, token);
        Err(GitHubError::Other("Not supported.".into()))
    }
    /// POST a JSON `body` to https://api.github.com{path} with the token; parsed JSON answer. Only
    /// used for GraphQL (`/graphql`), which needs a token.
    fn api_post(&self, path: &str, token: &str, body: &str) -> Result<Value, GitHubError> {
        let _ = (path, token, body);
        Err(GitHubError::Other("Not supported.".into()))
    }
    /// When the API rate limit resets (Unix seconds), as reported by the last API response.
    fn rate_reset(&self) -> Option<i64> {
        None
    }
}

// ---------------------------------------------------------------------------
// Data model (field order = key order written to projects.json, same as Python)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Id {
    Int(i64),
    Str(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Release {
    pub id: Id,
    pub tag: String,
    pub name: String,
    pub published_at: String,
    pub url: String,
    pub prerelease: bool,
    pub source: String, // "release" | "tag" | "feed"
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub owner: String,
    pub repo: String,
    /// Only for projects that are not on github.com: "codeberg.org", or "http://host:3000" when typed so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// "gitlab" or "gitea" (Forgejo / Codeberg speak the Gitea API). Present together with `host`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub title: String,
    pub description: String,
    pub html_url: String,
    pub include_prereleases: bool,
    pub fmt: Option<i64>,
    pub latest: Option<Release>,
    pub seen_id: Option<Id>,
    pub seen_tag: Option<String>,
    pub last_checked: String,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<String>,
    /// Added by "Sync stars". Only these are offered for removal once they are unstarred;
    /// projects added by hand are never touched by a sync.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub starred: bool,
    /// Starred by the user. Only written when true.
    #[serde(default, skip_serializing_if = "is_false")]
    pub favorite: bool,
    /// User-defined tags, cleaned and sorted A-Z (any case). Only written when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// The repository's own topics on its host (GitHub topics, GitLab / Gitea topics), offered as
    /// tag suggestions. Only written when there are some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<String>,
    /// The user's tab this project is in (a tab name, see tabs.rs); None = the built-in "Main" tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<String>,
    /// Fields this version does not know (written by a newer version), kept as they were so that
    /// saving the file never drops them.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// The project fields this version reads; anything else goes to `Project::extra`.
const PROJECT_KEYS: [&str; 20] = [
    "owner", "repo", "host", "kind", "title", "description", "html_url", "include_prereleases", "fmt", "latest",
    "seen_id", "seen_tag", "last_checked", "error", "custom_name", "starred", "favorite", "tags", "topics", "tab",
];
/// The settings this version reads; anything else goes to `Settings::extra`.
const SETTINGS_KEYS: [&str; 25] = [
    "token", "token_protected", "check_on_launch", "theme", "sort_col", "sort_asc", "github_user", "last_sync",
    "search_tags", "topics_as_tags", "stars_two_way", "update_color", "tag_colors", "window", "tag_rules", "dup_ignored", "min_version",
    "tabs", "tab", "search_all_tabs", "check_every", "tray", "resume_keys", "resume_at", "check_at",
];
/// Unknown fields kept per object: at most this many, and at most this many bytes of JSON in all
/// (an imported file cannot make the list huge).
const MAX_EXTRA_KEYS: usize = 50;
const MAX_EXTRA_BYTES: usize = 32 * 1024;

/// The fields of `o` that are not in `known`, within the limits above (none if over them).
pub fn unknown_fields(o: &serde_json::Map<String, Value>, known: &[&str]) -> serde_json::Map<String, Value> {
    let extra: serde_json::Map<String, Value> = o.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
    let size = serde_json::to_string(&extra).map_or(usize::MAX, |t| t.len());
    if extra.len() > MAX_EXTRA_KEYS || size > MAX_EXTRA_BYTES {
        serde_json::Map::new()
    } else {
        extra
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_i64(n: &i64) -> bool {
    *n == 0
}

/// Window size, position and maximized state, restored on the next start. Size is in logical
/// units (100% scaling); x / y are screen pixels (virtual desktop, may be negative).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub maximized: bool,
}

const MAX_COORD: i64 = 100_000;

/// A clean WindowState from untrusted JSON, or None.
pub fn normalize_window(raw: Option<&Value>) -> Option<WindowState> {
    let o = raw?.as_object()?;
    let num = |k: &str| -> Option<i32> {
        let n = o.get(k)?.as_i64()?;
        if n.abs() > MAX_COORD { None } else { Some(n as i32) }
    };
    let (x, y, w, h) = (num("x")?, num("y")?, num("w")?, num("h")?);
    if w < 100 || h < 100 {
        return None;
    }
    Some(WindowState { x, y, w, h, maximized: o.get("maximized") == Some(&Value::Bool(true)) })
}

/// Where to open the window: (x, y, w, h) in pixels; x / y are None for "use the default place".
/// `monitors` are work areas (left, top, right, bottom). The title bar must overlap a monitor by at
/// least 100 x 30 pixels (scaled), else the saved position is dropped (monitor unplugged, resolution
/// changed) and only the size is kept. Size never goes below the minimum or above the monitor.
pub fn fit_window(win: &WindowState, monitors: &[(i32, i32, i32, i32)], min_w: i32, min_h: i32, scale: f64) -> (Option<i32>, Option<i32>, i32, i32) {
    let w = ((win.w as f64 * scale).round() as i32).max(min_w);
    let h = ((win.h as f64 * scale).round() as i32).max(min_h);
    if monitors.is_empty() {
        return (None, None, w, h);
    }
    let need_w = (100.0 * scale) as i32;
    let need_h = (30.0 * scale) as i32;
    let (x, y) = (win.x, win.y);
    for &(l, t, r, b) in monitors {
        let ow = (x + w).min(r) - x.max(l);
        let oh = (y + need_h).min(b) - y.max(t);
        if ow >= need_w.min(w) && oh >= need_h / 2 {
            return (Some(x), Some(y), w.min((r - l).max(min_w)), h.min((b - t).max(min_h)));
        }
    }
    let (l, t, r, b) = monitors[0];
    (None, None, w.min((r - l).max(min_w)), h.min((b - t).max(min_h)))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Settings {
    /// The token in plain text, in memory only. On disk it is `token_protected` (encrypted for the
    /// Windows account by the GUI); a plain `"token"` in an older file is read once and then dropped.
    #[serde(skip_serializing)]
    pub token: String,
    /// The token encrypted with Windows DPAPI (current user), base64. Written by the GUI.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub token_protected: String,
    pub check_on_launch: bool,
    pub theme: String, // "light" | "dark" | ""
    pub sort_col: String,
    pub sort_asc: bool,
    /// GitHub account whose starred repositories "Sync stars" reads. Blank + token = the token's owner.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub github_user: String,
    /// Local time ("YYYY-MM-DDTHH:MM:SS") of the last finished star sync or full update check.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub last_sync: String,
    /// Colours picked for tags: lowercase tag -> palette slot (see TAG_COLOR_NAMES). Tags not
    /// listed get an automatic colour.
    /// The search box searches tags only (the *Search: Tags* button), remembered between starts.
    #[serde(default, skip_serializing_if = "is_false")]
    pub search_tags: bool,
    /// Give newly added projects (by hand or by Sync stars) their topics as tags.
    #[serde(default, skip_serializing_if = "is_false")]
    pub topics_as_tags: bool,
    /// GitHub stars, two-way: adding a GitHub project stars it on the token owner's account and
    /// removing one unstars it. Off (the default) = stars are only read (Sync stars).
    #[serde(default, skip_serializing_if = "is_false")]
    pub stars_two_way: bool,
    /// Background of rows with an update: one of UPDATE_COLOR_NAMES in lowercase; "" = Sky (the default; Green before 1.4).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub update_color: String,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub tag_colors: std::collections::BTreeMap<String, usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowState>,
    /// Auto-tag rules: projects whose text matches a rule's words get its tags (see rules.rs).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tag_rules: Vec<TagRule>,
    /// Pairs of projects marked "Not duplicates" ("key1|key2", keys sorted); see dupes.rs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dup_ignored: Vec<String>,
    /// The user's tabs, in order (see tabs.rs). The built-in "Main" tab is not stored.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<Tab>,
    /// The tab shown, remembered between starts ("" = Main).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tab: String,
    /// A search or Show filter looks in every tab, not only the one shown.
    #[serde(skip_serializing_if = "is_false")]
    pub search_all_tabs: bool,
    /// Check every project every this many hours while the app runs (0 = off; Windows).
    #[serde(skip_serializing_if = "is_zero")]
    pub check_every: u32,
    /// Check every project daily at these local times ("HH:MM", sorted; the server).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub check_at: Vec<String>,
    /// Keep running in the notification area when the window is closed or minimized (Windows).
    #[serde(skip_serializing_if = "is_false")]
    pub tray: bool,
    /// Projects a check could not reach because of the rate limit, checked at `resume_at` (Unix
    /// seconds); see check.rs.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub resume_keys: Vec<String>,
    #[serde(skip_serializing_if = "is_zero_i64")]
    pub resume_at: i64,
    /// Settings this version does not know, kept as they were.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { token: String::new(), token_protected: String::new(), tag_rules: Vec::new(), dup_ignored: Vec::new(), tabs: Vec::new(), tab: String::new(), search_all_tabs: false, check_every: 0, check_at: Vec::new(), tray: false, resume_keys: Vec::new(), resume_at: 0, extra: Default::default(), check_on_launch: true, theme: String::new(), sort_col: String::new(), sort_asc: true, github_user: String::new(), last_sync: String::new(), search_tags: false, topics_as_tags: false, stars_two_way: false, update_color: String::new(), tag_colors: Default::default(), window: None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Data {
    /// The oldest version that may save this file without losing anything. Always written as
    /// DATA_MIN_VERSION; a version older than the value it reads must not save (see `can_save`).
    pub min_version: String,
    pub settings: Settings,
    pub projects: Vec<Project>,
    /// Top-level fields this version does not know, kept as they were.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
    /// The `min_version` found in the file when it was read ("" if none). Not written.
    #[serde(skip)]
    pub file_min_version: String,
}

/// What `min_version` says in files written by this version. Raise it only when the file format
/// changes so that an older version (2.6.0 or later) would damage it by saving.
///
/// `min_version` is a *file format* number, not the app's version: it started on GitHub Release
/// Tracker's numbering (2.6.0) and stays on it, so RepoRoost 1.0 and the 2.6 builds read the same
/// files. Compare it with DATA_FORMAT_VERSION, never with APP_VERSION.
pub const DATA_MIN_VERSION: &str = "2.6.0";

/// The newest file format this build understands: it may save any file whose `min_version` is at
/// most this (see `can_save`). Raise together with DATA_MIN_VERSION.
pub const DATA_FORMAT_VERSION: &str = "2.6.0";

impl Default for Data {
    fn default() -> Self {
        Data { min_version: DATA_MIN_VERSION.to_string(), settings: Settings::default(), projects: Vec::new(), extra: Default::default(), file_min_version: String::new() }
    }
}

/// "2.10.1" -> (2, 10, 1); missing or odd parts count as 0.
fn version_parts(v: &str) -> (u64, u64, u64) {
    let mut it = v.trim().trim_start_matches('v').split('.').map(|x| x.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u64>().unwrap_or(0));
    (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0))
}

/// May a build that understands file format `format` (DATA_FORMAT_VERSION) save a file whose
/// `min_version` is `file_min`? ("" = no requirement.)
pub fn can_save(file_min: &str, format: &str) -> bool {
    file_min.trim().is_empty() || version_parts(format) >= version_parts(file_min)
}

/// Standard base64 (with padding), for the encrypted token.
pub fn base64_encode(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Decodes standard base64 (padding optional); None for anything else.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let t = text.trim().trim_end_matches('=').as_bytes();
    if t.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(t.len() * 3 / 4);
    for c in t.chunks(4) {
        let mut n = 0u32;
        for (i, &b) in c.iter().enumerate() {
            n |= val(b)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if c.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if c.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------------------
// Small text helpers
// ---------------------------------------------------------------------------
fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-'
}

/// `^[A-Za-z0-9_.-]{1,100}$`
pub fn valid_name(s: &str) -> bool {
    let n = s.chars().count();
    (1..=100).contains(&n) && s.chars().all(is_name_char) && !s.chars().all(|c| c == '.') // no "." / ".." (path tricks)
}

fn take_name(s: &str) -> (&str, &str) {
    let end = s.char_indices().find(|(_, c)| !is_name_char(*c)).map(|(i, _)| i).unwrap_or(s.len());
    s.split_at(end)
}

/// Accept `https://github.com/owner/repo[/...]` or `owner/repo`.
pub fn parse_repo(text: &str) -> Option<(String, String)> {
    let text = text.trim();
    let mut rest = text;
    if let Some(r) = rest.strip_prefix("https://") {
        rest = r;
    } else if let Some(r) = rest.strip_prefix("http://") {
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("www.") {
        rest = r;
    }
    let found = if let Some(r) = rest.strip_prefix("github.com/") {
        let (owner, r) = take_name(r);
        let r = r.strip_prefix('/');
        match r {
            Some(r) if !owner.is_empty() => {
                let (repo, _) = take_name(r);
                if repo.is_empty() { None } else { Some((owner, repo)) }
            }
            _ => None,
        }
    } else {
        None
    };
    let (owner, repo) = match found {
        Some(x) => x,
        None => {
            let (owner, r) = take_name(text);
            let r = r.strip_prefix('/')?;
            let (repo, tail) = take_name(r);
            if owner.is_empty() || repo.is_empty() || !tail.is_empty() {
                return None;
            }
            (owner, repo)
        }
    };
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    if repo.is_empty() {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

fn trim_chars(s: &str, limit: usize) -> String {
    s.trim().chars().take(limit).collect()
}

fn str_field(v: Option<&Value>, limit: usize) -> String {
    match v {
        Some(Value::String(s)) => trim_chars(s, limit),
        _ => String::new(),
    }
}

/// Only ever open links that live on the project's own host, whatever a JSON file says.
pub fn safe_url(url: Option<&str>, base: &str, fallback: &str) -> String {
    match url {
        Some(u) if u.starts_with(&format!("{}/", base)) && u.chars().count() < 500 && !u.chars().any(|c| c.is_whitespace()) => u.to_string(),
        _ => fallback.to_string(),
    }
}

pub fn safe_github_url(url: Option<&str>, fallback: &str) -> String {
    safe_url(url, "https://github.com", fallback)
}

fn id_value(v: Option<&Value>) -> Option<Id> {
    match v {
        Some(Value::Number(n)) => n.as_i64().map(Id::Int),
        Some(Value::String(s)) => Some(Id::Str(s.chars().take(300).collect())),
        _ => None,
    }
}

/// One line, single spaces, at most MAX_CUSTOM_NAME characters.
pub fn clean_name(s: &str) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_CUSTOM_NAME).collect::<String>().trim().to_string()
}

pub fn url_quote(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-' || b == b'~' {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

pub fn url_unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let h = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(v) = h {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// Project helpers
// ---------------------------------------------------------------------------
fn host_of(p: &Project) -> Option<&str> {
    p.host.as_deref().filter(|h| !h.is_empty())
}

pub fn project_key(p: &Project) -> String {
    match host_of(p) {
        Some(h) => format!("{}/{}/{}", host_label(h), p.owner, p.repo).to_lowercase(),
        None => format!("{}/{}", p.owner, p.repo).to_lowercase(),
    }
}

pub fn project_base(p: &Project) -> String {
    match host_of(p) {
        Some(h) => host_base(h),
        None => "https://github.com".to_string(),
    }
}

pub fn repo_page(p: &Project) -> String {
    format!("{}/{}/{}", project_base(p), p.owner, p.repo)
}

/// The page listing the project's releases (used when no exact release link is known).
pub fn release_page(p: &Project) -> String {
    let tail = if p.kind.as_deref() == Some("gitlab") { "/-/releases" } else { "/releases" };
    format!("{}{}", repo_page(p), tail)
}

/// What the Repository column shows: owner/repo, with the host in front for other hosts.
pub fn repo_label(p: &Project) -> String {
    match host_of(p) {
        Some(h) => format!("{}/{}/{}", host_label(h), p.owner, p.repo),
        None => format!("{}/{}", p.owner, p.repo),
    }
}

/// What the Repository column shows: owner/repo (the host is in the Source column).
pub fn repo_path(p: &Project) -> String {
    format!("{}/{}", p.owner, p.repo)
}

/// Where the project lives: GitHub, GitLab, Codeberg, or the server's own address.
pub fn source_label(p: &Project) -> String {
    match host_of(p) {
        None => "GitHub".to_string(),
        Some(h) => {
            let shown = host_label(h);
            match shown.to_lowercase().as_str() {
                "github.com" => "GitHub".to_string(),
                "gitlab.com" => "GitLab".to_string(),
                "codeberg.org" => "Codeberg".to_string(),
                _ => shown.to_string(),
            }
        }
    }
}

/// Order of the Source column: GitHub, GitLab, Codeberg, then other servers A-Z.
fn source_key(p: &Project) -> (usize, String) {
    let name = source_label(p);
    let rank = ["GitHub", "GitLab", "Codeberg"].iter().position(|n| *n == name).unwrap_or(3);
    (rank, name.to_lowercase())
}

pub fn display_name(p: &Project) -> String {
    if let Some(c) = &p.custom_name {
        if !c.is_empty() {
            return c.clone();
        }
    }
    if p.title.is_empty() { p.repo.clone() } else { p.title.clone() }
}

pub fn has_update(p: &Project) -> bool {
    match &p.latest {
        Some(l) => Some(&l.id) != p.seen_id.as_ref(),
        None => false,
    }
}

pub fn status_text(p: &Project) -> String {
    if let Some(e) = &p.error {
        return format!("Error: {}", e);
    }
    let latest = match &p.latest {
        Some(l) => l,
        None => return "No releases published".into(),
    };
    if has_update(p) {
        let new = if !latest.tag.is_empty() { &latest.tag } else if !latest.name.is_empty() { &latest.name } else { "new release" };
        match &p.seen_tag {
            Some(old) if !old.is_empty() => format!("Update available: {} -> {}", old, new),
            _ => format!("Update available: {}", new),
        }
    } else {
        "Up to date".into()
    }
}

/// 0 update, 1 error, 2 no releases, 3 up to date.
pub fn status_rank(p: &Project) -> i32 {
    if p.error.is_some() {
        1
    } else if p.latest.is_none() {
        2
    } else if has_update(p) {
        0
    } else {
        3
    }
}

/// "error", "update", "none" (no releases) or "ok": the same split that colours the rows.
pub fn status_kind(p: &Project) -> &'static str {
    if p.error.is_some() {
        "error"
    } else if has_update(p) {
        "update"
    } else if p.latest.is_none() {
        "none"
    } else {
        "ok"
    }
}

/// Choices of the status filter: (value, menu text). "all" shows everything.
pub const STATUS_FILTERS: [(&str, &str); 7] = [
    ("all", "Any status"),
    ("favorite", "\u{2605} Favorites"),
    ("update", "Updates available"),
    ("error", "Errors"),
    ("ok", "Up to date"),
    ("none", "No releases"),
    ("duplicate", "Possible duplicates"),
];

/// Menu text of a status filter value ("All projects" for anything unknown).
pub fn status_filter_text(kind: &str) -> &'static str {
    STATUS_FILTERS.iter().find(|f| f.0 == kind).map_or(STATUS_FILTERS[0].1, |f| f.1)
}

/// Text of the *Show:* button for a filter value: the status filters, "untagged" and "tag:<name>".
pub fn filter_kind_text(kind: &str) -> String {
    if kind == "untagged" {
        return "No tags".to_string();
    }
    if let Some(t) = kind.strip_prefix("tag:") {
        let short: String = t.chars().take(16).collect();
        let more = if t.chars().count() > 16 { "\u{2026}" } else { "" };
        return format!("Tag: {}{}", short, more);
    }
    status_filter_text(kind).to_string()
}

/// Which projects (by index, in their current order) match the search text and the status
/// filter. Every word of the search text must appear (any case) in the project name, the
/// repository address, the source or a tag, so "emu rom" finds "Emu Roms" and "owner/emu-roms".
/// A word written `tag:name` only matches projects that have exactly that tag (any case). The
/// filter value can also be "untagged" or "tag:<name>". Only decides what is shown; nothing is
/// changed.
pub fn filter_matches(projects: &[Project], query: &str, kind: &str) -> Vec<bool> {
    filter_matches_mode(projects, query, kind, false)
}

/// Like `filter_matches`; with `tags_only` the search text is a comma-separated list of tags and
/// only tags are searched (every term must match one of the project's tags).
pub fn filter_matches_mode(projects: &[Project], query: &str, kind: &str, tags_only: bool) -> Vec<bool> {
    filter_matches_with(projects, query, kind, tags_only, &[])
}

/// The search word that finds projects without tags (in either kind of search, with other words).
pub const NO_TAGS_TERM: &str = "no:tags";

/// Like `filter_matches_mode`; `ignored` are the "Not duplicates" pairs, for the filter value
/// "duplicate" (projects in a group of possible duplicates, see dupes.rs).
pub fn filter_matches_with(projects: &[Project], query: &str, kind: &str, tags_only: bool, ignored: &[String]) -> Vec<bool> {
    if kind == "duplicate" {
        let mut dup = vec![false; projects.len()];
        for i in find_duplicates(projects, ignored).into_iter().flatten() {
            dup[i] = true;
        }
        let rest = filter_matches_with(projects, query, "all", tags_only, ignored);
        return dup.into_iter().zip(rest).map(|(a, b)| a && b).collect();
    }
    if tags_only {
        let terms = tag_terms(query);
        let known: std::collections::HashSet<String> = projects.iter().flat_map(|p| p.tags.iter().map(|t| t.to_lowercase())).collect();
        let by_kind = filter_matches_with(projects, "", kind, false, &[]);
        return projects
            .iter()
            .zip(by_kind)
            .map(|(p, ok)| ok && terms.iter().all(|t| if t == NO_TAGS_TERM { p.tags.is_empty() } else { tag_term_matches(p, t, &known) }))
            .collect();
    }
    let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
    let kind_tag = kind.strip_prefix("tag:").map(|t| t.to_lowercase());
    projects
        .iter()
        .map(|p| {
            if let Some(t) = &kind_tag {
                if !has_tag(p, t) {
                    return false;
                }
            } else if kind == "untagged" {
                if !p.tags.is_empty() {
                    return false;
                }
            } else if kind == "favorite" {
                if !p.favorite {
                    return false;
                }
            } else if kind != "all" && status_kind(p) != kind {
                return false;
            }
            if terms.is_empty() {
                return true;
            }
            let hay = format!("{} {} {} {}", display_name(p), repo_label(p), source_label(p), p.tags.join(" ")).to_lowercase();
            terms.iter().all(|t| match t.strip_prefix("tag:") {
                _ if t == NO_TAGS_TERM => p.tags.is_empty(),
                Some(tag) if !tag.is_empty() => has_tag(p, tag),
                _ => hay.contains(t.as_str()),
            })
        })
        .collect()
}

/// Project column text: a star in front of favorites. Display only; never sorted or searched.
pub fn star_name(p: &Project) -> String {
    if p.favorite { format!("\u{2605} {}", display_name(p)) } else { display_name(p) }
}

/// Text of the "Current release" cell.
pub fn release_label(p: &Project) -> String {
    let latest = match &p.latest {
        Some(l) => l,
        None => return "-".into(),
    };
    let mut s = if !latest.tag.is_empty() { latest.tag.clone() } else { latest.name.clone() };
    if latest.source == "tag" {
        s.push_str(" (tag)");
    } else if latest.prerelease {
        s.push_str(" (pre-release)");
    }
    if s.is_empty() { "-".into() } else { s }
}

pub fn published_label(p: &Project) -> String {
    let d: String = p.latest.as_ref().map(|l| l.published_at.chars().take(10).collect()).unwrap_or_default();
    if d.is_empty() { "-".into() } else { d }
}

pub fn checked_label(p: &Project) -> String {
    let s: String = p.last_checked.chars().take(16).collect::<String>().replace('T', " ");
    if s.is_empty() { "never".into() } else { s }
}

pub fn apply_result(p: &mut Project, latest: Option<Release>, err: Option<String>, now: &str) {
    p.last_checked = now.to_string();
    if let Some(e) = err {
        p.error = Some(e);
        return;
    }
    p.error = None;
    if let Some(l) = &latest {
        if p.seen_tag.as_deref().map_or(false, |t| !t.is_empty() && t == l.tag) {
            // Same release as already seen; only the ID scheme differs (API id vs feed id).
            p.seen_id = Some(l.id.clone());
        } else if p.fmt != Some(2) && p.seen_id.is_none() {
            p.seen_id = Some(l.id.clone());
            p.seen_tag = Some(l.tag.clone());
        }
    }
    p.latest = latest;
    p.fmt = Some(2);
}

// ---------------------------------------------------------------------------
// Highlight of rows with an update
// ---------------------------------------------------------------------------
/// Highlight colours for rows with an update (the GUI holds the actual colours, per theme).
/// The first one is the default.
pub const UPDATE_COLOR_NAMES: [&str; 10] = ["Sky", "Green", "Yellow", "Blue", "Teal", "Purple", "Pink", "Orange", "Red", "Grey"];

/// Index into UPDATE_COLOR_NAMES of a stored setting ("" or anything unknown = 0, Sky).
pub fn update_color_index(setting: &str) -> usize {
    UPDATE_COLOR_NAMES.iter().position(|n| n.eq_ignore_ascii_case(setting.trim())).unwrap_or(0)
}

/// How a highlight choice is stored: "" for the default (Sky), else the lowercase name.
pub fn clean_update_color(name: &str) -> &'static str {
    match update_color_index(name) {
        0 => "",
        i => match UPDATE_COLOR_NAMES[i] {
            "Green" => "green",
            "Yellow" => "yellow",
            "Blue" => "blue",
            "Teal" => "teal",
            "Purple" => "purple",
            "Pink" => "pink",
            "Orange" => "orange",
            "Red" => "red",
            _ => "grey",
        },
    }
}


// ---------------------------------------------------------------------------
// Normalizing untrusted input
// ---------------------------------------------------------------------------
fn normalize_release(v: Option<&Value>, base: &str, fallback: &str) -> Option<Release> {
    let r = v?.as_object()?;
    let tag = str_field(r.get("tag"), 200);
    let id = match id_value(r.get("id")) {
        Some(i) => i,
        None if !tag.is_empty() => Id::Str(tag.clone()),
        None => return None,
    };
    let source = match r.get("source").and_then(|s| s.as_str()) {
        Some(s @ ("release" | "tag" | "feed")) => s.to_string(),
        _ => "release".to_string(),
    };
    Some(Release {
        id,
        tag,
        name: str_field(r.get("name"), 300),
        published_at: str_field(r.get("published_at"), 40),
        url: safe_url(r.get("url").and_then(|u| u.as_str()), base, fallback),
        prerelease: r.get("prerelease").map_or(false, truthy),
        source,
    })
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::Number(n) => n.as_f64().map_or(true, |f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// A clean project from untrusted input (an object, or an `owner/repo` string / GitHub URL).
pub fn normalize_project(raw: &Value) -> Option<Project> {
    let obj;
    let owned;
    let o = match raw {
        Value::String(s) => {
            let r = parse_project_ref(s)?;
            if !r.host.is_empty() && r.kind.is_none() {
                return None; // an unknown server cannot be identified offline
            }
            let (owner, repo) = split_path(&r.segs);
            owned = if r.host.is_empty() {
                json!({ "owner": owner, "repo": repo })
            } else {
                json!({ "owner": owner, "repo": repo, "host": r.host, "kind": r.kind })
            };
            obj = owned.as_object()?;
            obj
        }
        Value::Object(o) => o,
        _ => return None,
    };
    let owner = o.get("owner")?.as_str()?;
    let repo = o.get("repo")?.as_str()?;
    let (host, kind): (Option<String>, Option<String>) = match o.get("host") {
        None | Some(Value::Null) => (None, None),
        Some(Value::String(h)) if h.is_empty() || h == "github.com" => (None, None),
        Some(Value::String(h)) => {
            let h = h.to_lowercase();
            match o.get("kind").and_then(|k| k.as_str()) {
                Some(k @ ("gitlab" | "gitea")) if valid_host(&h) => (Some(h), Some(k.to_string())),
                _ => return None,
            }
        }
        _ => return None,
    };
    let owner_ok = if host.is_some() {
        let n = owner.split('/').count();
        (1..MAX_PATH_SEGMENTS).contains(&n) && owner.split('/').all(valid_name)
    } else {
        valid_name(owner)
    };
    if !owner_ok || !valid_name(repo) {
        return None;
    }
    let title = str_field(o.get("title"), 200);
    let custom = match o.get("custom_name") {
        Some(Value::String(s)) => clean_name(s),
        _ => String::new(),
    };
    let error = str_field(o.get("error"), 300);
    let seen_tag = str_field(o.get("seen_tag"), 200);
    let mut p = Project {
        owner: owner.to_string(),
        repo: repo.to_string(),
        host,
        kind,
        title: if title.is_empty() { repo.to_string() } else { title },
        description: str_field(o.get("description"), 500),
        html_url: String::new(),
        include_prereleases: o.get("include_prereleases").map_or(true, truthy),
        fmt: if o.get("fmt").and_then(|f| f.as_i64()) == Some(2) { Some(2) } else { None },
        latest: None,
        seen_id: id_value(o.get("seen_id")),
        seen_tag: if seen_tag.is_empty() { None } else { Some(seen_tag) },
        last_checked: str_field(o.get("last_checked"), 40),
        error: if error.is_empty() { None } else { Some(error) },
        custom_name: if custom.is_empty() { None } else { Some(custom) },
        starred: o.get("starred").map_or(false, truthy),
        favorite: o.get("favorite") == Some(&Value::Bool(true)),
        tags: match o.get("tags") {
            Some(Value::Array(a)) => clean_tags(a.iter().filter_map(|t| t.as_str())),
            _ => Vec::new(),
        },
        topics: topics_from(o.get("topics")),
        tab: match o.get("tab") {
            Some(Value::String(s)) => Some(clean_tab_name(s)).filter(|t| !t.is_empty()),
            _ => None,
        },
        extra: unknown_fields(o, &PROJECT_KEYS),
    };
    let base = project_base(&p);
    p.html_url = safe_url(o.get("html_url").and_then(|u| u.as_str()), &base, &repo_page(&p));
    p.latest = normalize_release(o.get("latest"), &base, &release_page(&p));
    Some(p)
}

/// (projects, skipped) or None if there is no project list. Accepts {"projects": [...]}, a bare list,
/// and lists of plain `owner/repo` strings or GitHub URLs.
pub fn parse_import(raw: &Value) -> Option<(Vec<Project>, usize)> {
    let items = match raw {
        Value::Object(o) => o.get("projects")?.as_array()?,
        Value::Array(a) => a,
        _ => return None,
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut skipped = items.len().saturating_sub(MAX_PROJECTS);
    for item in items.iter().take(MAX_PROJECTS) {
        match normalize_project(item) {
            Some(p) if seen.insert(project_key(&p)) => out.push(p),
            _ => skipped += 1,
        }
    }
    Some((out, skipped))
}

/// For incoming projects that are already listed, add their tags to the listed ones (an import
/// never drops tags). Returns how many listed projects got new tags.
pub fn merge_tags_from(existing: &mut [Project], incoming: &[Project]) -> usize {
    let by_key: std::collections::HashMap<String, &Project> = incoming.iter().map(|p| (project_key(p), p)).collect();
    let mut changed = 0;
    for p in existing.iter_mut() {
        if let Some(inc) = by_key.get(&project_key(p)) {
            if inc.tags.is_empty() {
                continue;
            }
            let merged = clean_tags(p.tags.iter().chain(inc.tags.iter()).map(|t| t.as_str()));
            if merged != p.tags {
                p.tags = merged;
                changed += 1;
            }
            if p.topics.is_empty() && !inc.topics.is_empty() {
                p.topics = inc.topics.clone();
            }
        }
    }
    changed
}

/// Add incoming projects that are not already listed. Returns how many were added.
pub fn merge_projects(existing: &mut Vec<Project>, incoming: Vec<Project>) -> usize {
    let mut keys: std::collections::HashSet<String> = existing.iter().map(project_key).collect();
    let mut added = 0;
    for p in incoming {
        if keys.insert(project_key(&p)) {
            existing.push(p);
            added += 1;
        }
    }
    added
}

/// What `apply_import` did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportReport {
    /// Merge: projects added / already listed / listed ones that got new tags. Replace: `added` is
    /// the new list's size.
    pub added: usize,
    pub already: usize,
    pub retagged: usize,
    /// Merge: rules added or extended. Replace: rules in the file (0 = the file had none, mine kept).
    pub rules: usize,
    /// Merge: tabs added. Replace: tabs in the file (0 = the file had none, mine kept).
    pub tabs: usize,
    /// Imported projects in Main that a tab rule moved into a tab.
    pub moved: usize,
}

/// Import `projects` (from `parse_import(raw)`) and what else the file carries (tag colours, rules,
/// tabs) into `data`. Merge keeps everything that is here and adds what is new; Replace uses the
/// file's list (and its rules and tabs, when it has any) instead.
pub fn apply_import(data: &mut Data, raw: &Value, projects: Vec<Project>, replace: bool) -> ImportReport {
    let colors = parse_import_colors(raw);
    let rules = parse_import_rules(raw);
    let tabs = parse_import_tabs(raw);
    let incoming: Vec<String> = projects.iter().map(project_key).collect();
    let s = &mut data.settings;
    let mut r = ImportReport::default();
    if replace {
        r.added = projects.len();
        data.projects = projects;
        merge_tag_colors(&mut s.tag_colors, &colors, true);
        // a file without rules or tabs (an older export) leaves those alone
        r.rules = rules.len();
        if !rules.is_empty() {
            s.tag_rules = rules;
        }
        r.tabs = tabs.len();
        if !tabs.is_empty() {
            s.tabs = tabs;
        }
    } else {
        let total = projects.len();
        // projects already listed keep theirs, plus the file's tags (an import never drops tags)
        r.retagged = merge_tags_from(&mut data.projects, &projects);
        r.added = merge_projects(&mut data.projects, projects);
        r.already = total - r.added;
        merge_tag_colors(&mut s.tag_colors, &colors, false);
        r.rules = merge_rules(&mut s.tag_rules, &rules);
        r.tabs = merge_tabs(&mut s.tabs, &tabs);
    }
    // projects naming a tab the list lacks get it (counted as added on Merge)
    let created = reconcile_tabs(&mut s.tabs, &mut data.projects);
    if !replace {
        r.tabs += created;
    }
    if find_tab(&s.tabs, &s.tab).is_none() {
        s.tab.clear();
    }
    // tab rules: imported projects in Main that carry a rule's tag go to that tab
    r.moved = apply_tab_rules(&mut data.projects, &s.tabs, Some(&incoming));
    r
}

/// The status message for an import (the same words in every version of the app).
pub fn import_message(r: &ImportReport, replace: bool) -> String {
    let mut m = if replace {
        format!("Imported: list replaced with {}.", plural(r.added, "project"))
    } else {
        let tags = if r.retagged > 0 { format!(" (tags added to {})", r.retagged) } else { String::new() };
        format!("Imported: {} new, {} already in the list{}.", r.added, r.already, tags)
    };
    if r.rules > 0 {
        m.push_str(&if replace { format!(" Auto-tag rules replaced ({}).", r.rules) } else { format!(" {} added or extended.", plural(r.rules, "auto-tag rule")) });
    }
    if r.tabs > 0 {
        m.push_str(&if replace { format!(" Tabs replaced ({}).", r.tabs) } else { format!(" {} added.", plural(r.tabs, "tab")) });
    }
    if r.moved > 0 {
        m.push_str(&format!(" Tab rules moved {} into their tabs.", plural(r.moved, "project")));
    }
    m
}

/// Export payload: the projects (with their tags and tab), the colours picked for the tags they use,
/// the auto-tag rules and the tabs. The access token (and every other setting) is deliberately never
/// included. Older versions read the projects and colours and ignore the rest.
pub fn build_export(projects: &[Project], settings: &Settings, now: &str) -> Value {
    let used: std::collections::HashSet<String> = projects.iter().flat_map(|p| p.tags.iter().map(|t| t.to_lowercase())).collect();
    let colors: std::collections::BTreeMap<&String, &usize> = settings.tag_colors.iter().filter(|(k, _)| used.contains(*k)).collect();
    let mut v = json!({ "app": APP_NAME, "format": 2, "exported_at": now });
    if !colors.is_empty() {
        v["tag_colors"] = json!(colors);
    }
    if !settings.tag_rules.is_empty() {
        v["tag_rules"] = json!(settings.tag_rules);
    }
    if !settings.tabs.is_empty() {
        v["tabs"] = json!(settings.tabs);
    }
    v["projects"] = json!(projects);
    v
}

/// Tag colours in an imported file (from `build_export`); empty if there are none.
pub fn parse_import_colors(raw: &Value) -> std::collections::BTreeMap<String, usize> {
    normalize_tag_colors(raw.get("tag_colors"))
}

/// Take tag colours from an import. `overwrite` false: only tags without a colour of their own get
/// one; true: the file's colours win. Returns how many colours were set.
pub fn merge_tag_colors(mine: &mut std::collections::BTreeMap<String, usize>, incoming: &std::collections::BTreeMap<String, usize>, overwrite: bool) -> usize {
    let mut n = 0;
    for (k, &v) in incoming {
        if (overwrite || !mine.contains_key(k)) && mine.get(k) != Some(&v) {
            mine.insert(k.clone(), v);
            n += 1;
        }
    }
    n
}

// ---------------------------------------------------------------------------
// Storage
// ---------------------------------------------------------------------------
pub fn parse_data(text: &str) -> Option<Data> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let v: Value = serde_json::from_str(text).ok()?;
    let obj = v.as_object()?;
    if let Some(p) = obj.get("projects") {
        if !p.is_array() {
            return None;
        }
    }
    let mut data = Data { file_min_version: str_field(obj.get("min_version"), 20), extra: unknown_fields(obj, &["min_version", "settings", "projects"]), ..Data::default() };
    if let Some(s) = obj.get("settings").and_then(|s| s.as_object()) {
        data.settings.extra = unknown_fields(s, &SETTINGS_KEYS);
        data.settings.token = str_field(s.get("token"), 200);
        let protected = str_field(s.get("token_protected"), 8000);
        if base64_decode(&protected).is_some() {
            data.settings.token_protected = protected;
        }
        data.settings.tag_rules = normalize_rules(s.get("tag_rules"));
        data.settings.dup_ignored = normalize_dup_ignored(s.get("dup_ignored"));
        data.settings.check_on_launch = s.get("check_on_launch").map_or(true, truthy);
        data.settings.theme = match s.get("theme").and_then(|t| t.as_str()) {
            Some(t @ ("light" | "dark")) => t.to_string(),
            _ => String::new(),
        };
        data.settings.sort_col = match s.get("sort_col").and_then(|t| t.as_str()) {
            Some(c) if SORTABLE.contains(&c) => c.to_string(),
            _ => String::new(),
        };
        data.settings.sort_asc = s.get("sort_asc") != Some(&Value::Bool(false));
        data.settings.github_user = clean_user(&str_field(s.get("github_user"), 100)).unwrap_or_default();
        data.settings.last_sync = str_field(s.get("last_sync"), 19);
        data.settings.window = normalize_window(s.get("window"));
        data.settings.tag_colors = normalize_tag_colors(s.get("tag_colors"));
        data.settings.search_tags = s.get("search_tags") == Some(&Value::Bool(true));
        data.settings.topics_as_tags = s.get("topics_as_tags") == Some(&Value::Bool(true));
        data.settings.stars_two_way = s.get("stars_two_way") == Some(&Value::Bool(true));
        data.settings.update_color = s.get("update_color").and_then(|v| v.as_str()).map(|c| clean_update_color(c).to_string()).unwrap_or_default();
        data.settings.tabs = normalize_tabs(s.get("tabs"));
        data.settings.tab = clean_tab_name(&str_field(s.get("tab"), 100));
        data.settings.search_all_tabs = s.get("search_all_tabs") == Some(&Value::Bool(true));
        data.settings.check_every = s.get("check_every").and_then(|v| v.as_u64()).map_or(0, |h| h.min(24 * 7) as u32);
        data.settings.check_at = match s.get("check_at") {
            Some(Value::Array(a)) => {
                let text: Vec<&str> = a.iter().filter_map(|t| t.as_str()).take(24).collect();
                parse_check_times(&text.join(",")).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        data.settings.tray = s.get("tray") == Some(&Value::Bool(true));
        data.settings.resume_keys = match s.get("resume_keys") {
            Some(Value::Array(a)) => a.iter().filter_map(|k| k.as_str()).filter(|k| k.len() <= 400).map(String::from).take(MAX_PROJECTS).collect(),
            _ => Vec::new(),
        };
        data.settings.resume_at = if data.settings.resume_keys.is_empty() { 0 } else { s.get("resume_at").and_then(|v| v.as_i64()).unwrap_or(0).max(0) };
    }
    data.projects = parse_import(&v).map(|(p, _)| p).unwrap_or_default();
    reconcile_tabs(&mut data.settings.tabs, &mut data.projects);
    data.settings.tab = find_tab(&data.settings.tabs, &data.settings.tab).map(|i| data.settings.tabs[i].name.clone()).unwrap_or_default();
    Some(data)
}

/// Text for the "last sync" label at the bottom of the window, e.g. "Last sync: Nov 25, 2026, 3:05 PM".
/// `iso` is a local "YYYY-MM-DDTHH:MM:SS" time.
pub fn last_sync_label(iso: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let num = |r: std::ops::Range<usize>| iso.get(r).and_then(|s| s.parse::<u32>().ok());
    let b = iso.as_bytes();
    let parts = if b.len() >= 16 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' {
        num(0..4).zip(num(5..7)).zip(num(8..10)).zip(num(11..13)).zip(num(14..16))
    } else {
        None
    };
    match parts {
        Some(((((y, mo), d), h), mi)) if (1..=12).contains(&mo) && h < 24 && mi < 60 => {
            let (h12, ampm) = match h {
                0 => (12, "AM"),
                1..=11 => (h, "AM"),
                12 => (12, "PM"),
                _ => (h - 12, "PM"),
            };
            format!("Last sync: {} {}, {}, {}:{:02} {}", MONTHS[mo as usize - 1], d, y, h12, mi, ampm)
        }
        _ => "Last sync: never".to_string(),
    }
}

pub fn data_to_json(data: &Data) -> String {
    serde_json::to_string_pretty(data).unwrap_or_else(|_| "{}".into())
}

// ---------------------------------------------------------------------------
// Sorting (same rules as the Python version)
// ---------------------------------------------------------------------------
fn title_key(p: &Project) -> String {
    display_name(p).to_lowercase()
}

fn published(p: &Project) -> &str {
    p.latest.as_ref().map_or("", |l| l.published_at.as_str())
}

/// Returns the indexes of `projects` in display order. col "" = updates first, then A-Z.
pub fn sort_order(projects: &[Project], col: &str, asc: bool) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..projects.len()).collect();
    let dir = |o: Ordering| if asc { o } else { o.reverse() };
    match col {
        "status" => {
            let sign = if asc { 1 } else { -1 };
            idx.sort_by(|&a, &b| {
                let (pa, pb) = (&projects[a], &projects[b]);
                (sign * status_rank(pa), title_key(pa), project_key(pa)).cmp(&(sign * status_rank(pb), title_key(pb), project_key(pb)))
            });
        }
        "name" => idx.sort_by(|&a, &b| {
            let (pa, pb) = (&projects[a], &projects[b]);
            dir((title_key(pa), project_key(pa)).cmp(&(title_key(pb), project_key(pb))))
        }),
        // what the column shows (owner/repo); the full key only breaks ties
        "repo" => idx.sort_by(|&a, &b| {
            let (pa, pb) = (&projects[a], &projects[b]);
            dir((repo_path(pa).to_lowercase(), project_key(pa)).cmp(&(repo_path(pb).to_lowercase(), project_key(pb))))
        }),
        // GitHub, GitLab, Codeberg, then other servers A-Z. Same source: A-Z by name in either
        // direction (the second sort is stable, so the name order is kept).
        "source" => {
            idx.sort_by(|&a, &b| {
                let (pa, pb) = (&projects[a], &projects[b]);
                (title_key(pa), project_key(pa)).cmp(&(title_key(pb), project_key(pb)))
            });
            idx.sort_by(|&a, &b| dir(source_key(&projects[a]).cmp(&source_key(&projects[b]))));
        }
        // A-Z by the tags (the first tag decides, then the next ...); untagged projects always
        // come last, A-Z by name.
        "tags" => {
            let tag_key = |p: &Project| p.tags.iter().map(|t| t.to_lowercase()).collect::<Vec<_>>();
            let name_key = |p: &Project| (title_key(p), project_key(p));
            let (mut tagged, mut untagged): (Vec<usize>, Vec<usize>) = idx.into_iter().partition(|&i| !projects[i].tags.is_empty());
            tagged.sort_by(|&a, &b| {
                let (pa, pb) = (&projects[a], &projects[b]);
                dir(tag_key(pa).cmp(&tag_key(pb))).then_with(|| name_key(pa).cmp(&name_key(pb)))
            });
            untagged.sort_by(|&a, &b| name_key(&projects[a]).cmp(&name_key(&projects[b])));
            tagged.extend(untagged);
            idx = tagged;
        }
        "published" => {
            let (mut dated, mut undated): (Vec<usize>, Vec<usize>) = idx.into_iter().partition(|&i| !published(&projects[i]).is_empty());
            dated.sort_by(|&a, &b| {
                let (pa, pb) = (&projects[a], &projects[b]);
                dir((published(pa), title_key(pa)).cmp(&(published(pb), title_key(pb))))
            });
            undated.sort_by_key(|&i| title_key(&projects[i]));
            dated.extend(undated);
            idx = dated;
        }
        // the list's own order (rearranged by hand)
        "manual" => {}
        _ => idx.sort_by(|&a, &b| {
            let (pa, pb) = (&projects[a], &projects[b]);
            (!has_update(pa), title_key(pa)).cmp(&(!has_update(pb), title_key(pb)))
        }),
    }
    idx
}

/// Store the order a sort shows as the list's own order, so switching to "manual" (rearranging by
/// hand) starts from what is on screen.
pub fn adopt_order(projects: &mut Vec<Project>, col: &str, asc: bool) {
    let order = sort_order(projects, col, asc);
    let mut taken: Vec<Option<Project>> = projects.drain(..).map(Some).collect();
    projects.extend(order.into_iter().filter_map(|i| taken[i].take()));
}

/// Move project `key` next to `target`: just before it, or just after it with `after`. Returns true
/// if the order changed.
pub fn move_project(projects: &mut Vec<Project>, key: &str, target: &str, after: bool) -> bool {
    if key == target {
        return false;
    }
    let Some(from) = projects.iter().position(|p| project_key(p) == key) else { return false };
    let p = projects.remove(from);
    let Some(t) = projects.iter().position(|q| project_key(q) == target) else {
        projects.insert(from, p);
        return false;
    };
    let at = if after { t + 1 } else { t };
    projects.insert(at, p);
    at != from
}

// ---------------------------------------------------------------------------
// Release lookup
// ---------------------------------------------------------------------------
fn release_from_api(r: &Value) -> Release {
    let s = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let tag = s("tag_name");
    let published = if !s("published_at").is_empty() { s("published_at") } else { s("created_at") };
    Release {
        id: id_value(r.get("id")).unwrap_or_else(|| Id::Str(tag.clone())),
        tag,
        name: s("name"),
        published_at: published,
        url: s("html_url"),
        prerelease: r.get("prerelease").map_or(false, truthy),
        source: "release".into(),
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RepoInfo {
    pub owner: String,
    pub repo: String,
    pub title: String,
    pub description: String,
    pub html_url: String,
    pub host: Option<String>,
    pub kind: Option<String>,
    /// The repository's topics (cleaned like tags).
    pub topics: Vec<String>,
}

/// Topics from an API answer (a JSON list of strings), cleaned like tags.
pub fn topics_from(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(a)) => clean_tags(a.iter().filter_map(|t| t.as_str())),
        _ => Vec::new(),
    }
}

pub fn fetch_repo_info(net: &dyn Net, owner: &str, repo: &str, token: &str) -> Result<RepoInfo, GitHubError> {
    let d = net.api_get(&format!("/repos/{}/{}", owner, repo), token)?;
    let s = |k: &str| d.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let full = if s("full_name").is_empty() { format!("{}/{}", owner, repo) } else { s("full_name") };
    let (ro, rr) = full.split_once('/').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((owner.to_string(), repo.to_string()));
    Ok(RepoInfo {
        title: if s("name").is_empty() { rr.clone() } else { s("name") },
        description: s("description"),
        html_url: if s("html_url").is_empty() { format!("https://github.com/{}", full) } else { s("html_url") },
        owner: ro,
        repo: rr,
        host: None,
        kind: None,
        topics: topics_from(d.get("topics")),
    })
}

fn newest_release(net: &dyn Net, owner: &str, repo: &str, token: &str) -> Result<Option<Release>, GitHubError> {
    let data = match net.api_get(&format!("/repos/{}/{}/releases?per_page=10", owner, repo), token) {
        Ok(d) => d,
        // An existing repository without releases answers 200 with an empty list; a 404 here
        // means the repository itself is gone (or private), so do not hide it.
        Err(GitHubError::NotFound(_)) => return Err(GitHubError::not_found_check()),
        Err(e) => return Err(e),
    };
    for r in data.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        if !r.get("draft").map_or(false, truthy) {
            return Ok(Some(release_from_api(r)));
        }
    }
    Ok(None)
}

fn newest_tag(net: &dyn Net, owner: &str, repo: &str, token: &str) -> Result<Option<Release>, GitHubError> {
    let data = match net.api_get(&format!("/repos/{}/{}/tags?per_page=1", owner, repo), token) {
        Ok(d) => d,
        Err(GitHubError::NotFound(_)) => return Err(GitHubError::not_found_check()),
        Err(e) => return Err(e),
    };
    let t = match data.as_array().and_then(|a| a.first()) {
        Some(t) => t,
        None => return Ok(None),
    };
    let name = t.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let sha = t.get("commit").and_then(|c| c.get("sha")).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or(&name).to_string();
    Ok(Some(Release {
        id: Id::Str(sha),
        url: format!("https://github.com/{}/{}/releases/tag/{}", owner, repo, url_quote(&name)),
        tag: name,
        name: String::new(),
        published_at: String::new(),
        prerelease: false,
        source: "tag".into(),
    }))
}

/// 1. newest stable release (or newest incl. pre-releases), 2. newest pre-release when no stable one
/// exists, 3. newest git tag when there is no GitHub Release at all.
pub fn fetch_latest_release(net: &dyn Net, owner: &str, repo: &str, token: &str, include_pre: bool) -> Result<Option<Release>, GitHubError> {
    if !include_pre {
        match net.api_get(&format!("/repos/{}/{}/releases/latest", owner, repo), token) {
            Ok(v) => return Ok(Some(release_from_api(&v))),
            Err(GitHubError::NotFound(_)) => {}
            Err(e) => return Err(e),
        }
    }
    if let Some(r) = newest_release(net, owner, repo, token)? {
        return Ok(Some(r));
    }
    newest_tag(net, owner, repo, token)
}

// ----- tiny Atom reader (the feed is machine-written and regular; no XML crate needed) -----
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(end) = rest.find(';').filter(|&e| e <= 10) {
            let ent = &rest[1..end];
            let rep = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(c) = rep {
                out.push(c);
                rest = &rest[end + 1..];
                continue;
            }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Position of `<name` followed by a real tag-name boundary.
fn find_open(hay: &str, name: &str, from: usize) -> Option<usize> {
    let pat = format!("<{}", name);
    let mut pos = from;
    while let Some(i) = hay[pos..].find(&pat) {
        let at = pos + i;
        match hay[at + pat.len()..].chars().next() {
            Some(c) if c == '>' || c == '/' || c.is_whitespace() => return Some(at),
            _ => pos = at + pat.len(),
        }
    }
    None
}

fn element_text(hay: &str, name: &str) -> Option<String> {
    let at = find_open(hay, name, 0)?;
    let gt = hay[at..].find('>')? + at;
    if hay[..gt].ends_with('/') {
        return Some(String::new());
    }
    let close = format!("</{}>", name);
    let end = hay[gt + 1..].find(&close)? + gt + 1;
    Some(decode_entities(hay[gt + 1..end].trim()))
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let mut pos = 0;
    while let Some(i) = tag[pos..].find(name) {
        let at = pos + i;
        let before_ok = at == 0 || tag[..at].ends_with(char::is_whitespace);
        let after = &tag[at + name.len()..];
        let after_trim = after.trim_start();
        if before_ok && after_trim.starts_with('=') {
            let v = after_trim[1..].trim_start();
            let q = v.chars().next()?;
            if q == '"' || q == '\'' {
                let end = v[1..].find(q)?;
                return Some(decode_entities(&v[1..1 + end]));
            }
        }
        pos = at + name.len();
    }
    None
}

/// Newest release from the parsed feed text. Ok(None) = feed is empty.
pub fn parse_feed(body: &str, owner: &str, repo: &str) -> Result<Option<Release>, GitHubError> {
    if find_open(body, "feed", 0).is_none() {
        return Err(GitHubError::Other("Release feed was not valid XML.".into()));
    }
    let start = match find_open(body, "entry", 0) {
        Some(s) => s,
        None => return Ok(None),
    };
    let end = body[start..].find("</entry>").map_or(body.len(), |e| start + e);
    let entry = &body[start..end];
    let entry_id = element_text(entry, "id").unwrap_or_default();
    let title = element_text(entry, "title").unwrap_or_default();
    let updated = element_text(entry, "updated").unwrap_or_default();
    let mut href = String::new();
    let mut pos = 0;
    while let Some(at) = find_open(entry, "link", pos) {
        let gt = entry[at..].find('>').map_or(entry.len(), |g| at + g);
        let tag = &entry[at + 5..gt];
        if attr(tag, "rel").unwrap_or_else(|| "alternate".into()) == "alternate" {
            href = attr(tag, "href").unwrap_or_default();
            break;
        }
        pos = gt;
    }
    let marker = "/releases/tag/";
    let tag = if let Some(i) = href.find(marker) {
        url_unquote(&href[i + marker.len()..])
    } else if let Some(i) = entry_id.find("Repository/") {
        let r = &entry_id[i + "Repository/".len()..];
        let digits = r.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && r[digits..].starts_with('/') && r.len() > digits + 1 { r[digits + 1..].to_string() } else { String::new() }
    } else {
        String::new()
    };
    if entry_id.is_empty() && tag.is_empty() {
        return Ok(None);
    }
    Ok(Some(Release {
        id: Id::Str(if entry_id.is_empty() { tag.clone() } else { entry_id }),
        tag,
        name: title,
        published_at: updated,
        url: if href.is_empty() { format!("https://github.com/{}/{}/releases", owner, repo) } else { href },
        prerelease: false, // not reported by the feed
        source: "feed".into(),
    }))
}

pub fn fetch_latest_from_feed(net: &dyn Net, owner: &str, repo: &str) -> Result<Option<Release>, GitHubError> {
    let body = net.feed_get(owner, repo)?;
    parse_feed(&body, owner, repo)
}

/// Feed first (free, no quota); the API as fallback. Stable-only needs the API (the feed does not
/// mark pre-releases).
pub fn get_latest(net: &dyn Net, owner: &str, repo: &str, token: &str, include_pre: bool) -> Result<Option<Release>, GitHubError> {
    if include_pre {
        if let Ok(Some(r)) = fetch_latest_from_feed(net, owner, repo) {
            return Ok(Some(r));
        }
    }
    fetch_latest_release(net, owner, repo, token, include_pre)
}

// ---------------------------------------------------------------------------
// Other hosts: GitLab, Gitea / Forgejo (Codeberg) and self-hosted servers.
// Public repositories only, no token, official releases only (not bare tags).
// A GitHub project has no "host" / "kind" keys, so GitHub-only files stay as they were.
// ---------------------------------------------------------------------------
/// host -> kind ("gitea" also covers Forgejo, which speaks the same API)
pub const KNOWN_HOSTS: [(&str, &str); 4] = [("gitlab.com", "gitlab"), ("codeberg.org", "gitea"), ("gitea.com", "gitea"), ("code.forgejo.org", "gitea")];
pub const MAX_PATH_SEGMENTS: usize = 20;

fn known_kind(netloc: &str) -> Option<&'static str> {
    KNOWN_HOSTS.iter().find(|(h, _)| *h == netloc).map(|(_, k)| *k)
}

/// `^(http://)?[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?(:\d{1,5})?$`
pub fn valid_host(h: &str) -> bool {
    let rest = h.strip_prefix("http://").unwrap_or(h);
    let (name, port) = match rest.split_once(':') {
        Some((n, p)) => (n, Some(p)),
        None => (rest, None),
    };
    if let Some(p) = port {
        if p.is_empty() || p.len() > 5 || !p.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
    }
    let b = name.as_bytes();
    let alnum = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    !b.is_empty() && b.len() <= 253 && alnum(b[0]) && alnum(b[b.len() - 1]) && b.iter().all(|&c| alnum(c) || c == b'.' || c == b'-')
}

/// Base URL of a stored host: "codeberg.org" -> https://codeberg.org; "http://x:3000" stays http.
pub fn host_base(host: &str) -> String {
    if host.starts_with("http://") { host.to_string() } else { format!("https://{}", host) }
}

pub fn host_label(host: &str) -> &str {
    host.strip_prefix("http://").unwrap_or(host)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectRef {
    /// "" = github.com; otherwise "example.org" (https) or "http://example.org:3000" (only when typed so).
    pub host: String,
    /// "gitlab" / "gitea" for known hosts, None for an unknown server (found out when adding).
    pub kind: Option<String>,
    /// [owner, repo] for GitHub / Gitea; the full path for GitLab (groups and subgroups).
    pub segs: Vec<String>,
}

fn strip_prefix_ci<'a>(s: &'a str, p: &str) -> Option<&'a str> {
    if s.len() >= p.len() && s.is_char_boundary(p.len()) && s[..p.len()].eq_ignore_ascii_case(p) { Some(&s[p.len()..]) } else { None }
}

pub fn split_path(segs: &[String]) -> (String, String) {
    match segs.split_last() {
        Some((last, head)) => (head.join("/"), last.clone()),
        None => (String::new(), String::new()),
    }
}

/// Understand a pasted project reference (GitHub, or any other host).
pub fn parse_project_ref(text: &str) -> Option<ProjectRef> {
    let text = text.trim();
    if let Some((o, r)) = parse_repo(text) {
        return Some(ProjectRef { host: String::new(), kind: None, segs: vec![o, r] });
    }
    let (https, rest) = if let Some(r) = strip_prefix_ci(text, "https://") {
        (true, Some(r))
    } else if let Some(r) = strip_prefix_ci(text, "http://") {
        (false, Some(r))
    } else {
        (true, None)
    };
    let (netloc, path): (String, String) = match rest {
        Some(r) => {
            let r = r.split_whitespace().next().unwrap_or(""); // a URL ends at the first whitespace
            let nend = r.find(['/', '?', '#']).unwrap_or(r.len());
            let path = r[nend..].split(['?', '#']).next().unwrap_or("");
            (r[..nend].to_ascii_lowercase(), path.to_string())
        }
        None => {
            // "codeberg.org/owner/repo" without the scheme
            if text.chars().any(|c| c.is_whitespace() || c == '?' || c == '#') {
                return None;
            }
            let end = text.find('/')?;
            let nl = text[..end].to_ascii_lowercase();
            let name = nl.split(':').next().unwrap_or("");
            if !name.contains('.') || name.split('.').any(|l| l.is_empty() || !l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')) {
                return None;
            }
            (nl, text[end..].to_string())
        }
    };
    if netloc.contains('@') || netloc == "github.com" || netloc == "www.github.com" {
        return None;
    }
    let host = if https { netloc.clone() } else { format!("http://{}", netloc) };
    if !valid_host(&host) {
        return None;
    }
    let kind = known_kind(&netloc);
    let mut path = path.split("/-/").next().unwrap_or("").to_string();
    if path.ends_with("/-") {
        path.truncate(path.len() - 2);
    }
    let mut segs: Vec<String> = path.split('/').filter(|x| !x.is_empty()).map(String::from).collect();
    if let Some(l) = segs.last_mut() {
        if let Some(x) = l.strip_suffix(".git") {
            *l = x.to_string();
        }
    }
    if segs.len() < 2 || segs.len() > MAX_PATH_SEGMENTS || !segs.iter().all(|x| valid_name(x)) {
        return None;
    }
    if kind == Some("gitea") {
        segs.truncate(2);
    }
    Some(ProjectRef { host, kind: kind.map(String::from), segs })
}

fn api_url(base: &str, kind: &str, path: &[String], tail: &str) -> String {
    if kind == "gitea" {
        format!("{}/api/v1/repos/{}{}", base, path.iter().map(|x| url_quote(x)).collect::<Vec<_>>().join("/"), tail)
    } else {
        format!("{}/api/v4/projects/{}{}", base, url_quote(&path.join("/")), tail)
    }
}

fn host_info(net: &dyn Net, base: &str, host: &str, kind: &str, path: &[String]) -> Result<RepoInfo, GitHubError> {
    let d = net.http_json(&api_url(base, kind, path, ""))?;
    if !d.is_object() {
        return Err(GitHubError::Other("Unexpected answer from the server.".into()));
    }
    let key = if kind == "gitea" { "full_name" } else { "path_with_namespace" };
    let full = d.get(key).and_then(|v| v.as_str()).filter(|s| !s.is_empty()).ok_or_else(|| GitHubError::NotFound("Not found on this server.".into()))?;
    let parts: Vec<String> = full.split('/').map(String::from).collect();
    if !(2..=MAX_PATH_SEGMENTS).contains(&parts.len()) || !parts.iter().all(|x| valid_name(x)) {
        return Err(GitHubError::Other("Unexpected project name from the server.".into()));
    }
    let (owner, repo) = split_path(&parts);
    let page = format!("{}/{}", base, full);
    let url_key = if kind == "gitea" { "html_url" } else { "web_url" };
    let title = str_field(d.get("name"), 200);
    Ok(RepoInfo {
        title: if title.is_empty() { repo.clone() } else { title },
        description: str_field(d.get("description"), 500),
        html_url: safe_url(d.get(url_key).and_then(|v| v.as_str()), base, &page),
        owner,
        repo,
        host: Some(host.to_string()),
        kind: Some(kind.to_string()),
        topics: {
            let t = topics_from(d.get("topics"));
            if t.is_empty() { topics_from(d.get("tag_list")) } else { t }
        },
    })
}

/// One release object from the server -> this app's release (None if unusable).
fn host_release(base: &str, kind: &str, owner: &str, repo: &str, r: &Value) -> Option<Release> {
    if !r.is_object() || r.get("draft").map_or(false, truthy) {
        return None;
    }
    let tag = str_field(r.get("tag_name"), 200);
    if tag.is_empty() {
        return None;
    }
    let full = format!("{}/{}", owner, repo);
    let pick = |a: &str, b: &str| {
        let x = str_field(r.get(a), 40);
        if x.is_empty() { str_field(r.get(b), 40) } else { x }
    };
    let (id, when, url, fallback, pre) = if kind == "gitea" {
        let id = match r.get("id") {
            Some(Value::Number(n)) if n.is_i64() => Id::Int(n.as_i64().unwrap_or(0)),
            _ => Id::Str(tag.clone()),
        };
        (id, pick("published_at", "created_at"), r.get("html_url"), format!("{}/{}/releases/tag/{}", base, full, url_quote(&tag)), r.get("prerelease").map_or(false, truthy))
    } else {
        if r.get("upcoming_release").map_or(false, truthy) {
            return None; // dated in the future: not released yet
        }
        let url = r.get("_links").and_then(|l| l.get("self"));
        (Id::Str(tag.clone()), pick("released_at", "created_at"), url, format!("{}/{}/-/releases/{}", base, full, url_quote(&tag)), false)
    };
    Some(Release {
        id,
        name: str_field(r.get("name"), 300),
        published_at: when,
        url: safe_url(url.and_then(|v| v.as_str()), base, &fallback),
        prerelease: pre,
        source: "release".into(),
        tag,
    })
}

/// Newest official release of a project on another host, or None if it has none.
pub fn fetch_latest_host(net: &dyn Net, host: &str, kind: &str, owner: &str, repo: &str, include_pre: bool) -> Result<Option<Release>, GitHubError> {
    let base = host_base(host);
    let path: Vec<String> = format!("{}/{}", owner, repo).split('/').map(String::from).collect();
    let tail = if kind == "gitea" { "/releases?limit=10" } else { "/releases?per_page=10" };
    let data = net.http_json(&api_url(&base, kind, &path, tail))?;
    let arr = data.as_array().ok_or_else(|| GitHubError::Other("Unexpected answer from the server.".into()))?;
    let rels: Vec<Release> = arr.iter().filter_map(|r| host_release(&base, kind, owner, repo, r)).collect();
    if !include_pre {
        if let Some(r) = rels.iter().find(|r| !r.prerelease) {
            return Ok(Some(r.clone()));
        }
    }
    Ok(rels.into_iter().next())
}

/// Add-time lookup on another host: find out what the server is, check that the project exists and has
/// an official release.
pub fn resolve_project(net: &dyn Net, host: &str, kind: Option<&str>, segs: &[String], include_pre: bool) -> Result<(RepoInfo, Release), GitHubError> {
    let base = host_base(host);
    let kinds: Vec<&str> = match kind {
        Some(k) => vec![k],
        None => vec!["gitea", "gitlab"],
    };
    let mut last: Option<GitHubError> = None;
    for k in kinds {
        let path: &[String] = if k == "gitea" { &segs[..segs.len().min(2)] } else { segs };
        let attempt = host_info(net, &base, host, k, path).and_then(|info| {
            let latest = fetch_latest_host(net, host, k, &info.owner, &info.repo, include_pre)?;
            Ok((info, latest))
        });
        match attempt {
            Err(e @ GitHubError::Network(_)) => return Err(e), // unreachable: another kind will not help
            Err(e) => {
                if last.is_none() {
                    last = Some(e);
                }
            }
            Ok((info, None)) => {
                return Err(GitHubError::NoReleases(format!("{} has no official releases (only tags, or nothing yet), so it cannot be tracked.", info.title)));
            }
            Ok((info, Some(l))) => return Ok((info, l)),
        }
    }
    match last {
        Some(e) if kind.is_some() || !matches!(e, GitHubError::NotFound(_)) => Err(e),
        _ => Err(GitHubError::NotFound(format!("Could not find this project on {}. It must be a public repository on a GitLab, Gitea or Forgejo server.", host_label(host)))),
    }
}

/// Latest release for a GitHub project (host "") or one on another host.
pub fn fetch_latest_for(net: &dyn Net, host: &str, kind: Option<&str>, owner: &str, repo: &str, token: &str, include_pre: bool) -> Result<Option<Release>, GitHubError> {
    let r = if host.is_empty() {
        get_latest(net, owner, repo, token, include_pre)
    } else {
        fetch_latest_host(net, host, kind.unwrap_or("gitea"), owner, repo, include_pre)
    };
    match r {
        Err(GitHubError::NotFound(_)) => Err(GitHubError::not_found_check()),
        other => other,
    }
}

// ---------------------------------------------------------------------------
// Column layout (pixels at 96 DPI; the GUI scales them)
// ---------------------------------------------------------------------------
/// Project, Repository, Source, Current release, Published, Status, Last checked, Tags.
pub const COL_BASE: [i32; 8] = [220, 220, 110, 140, 120, 240, 130, 150];
pub const COL_MIN: [i32; 8] = [120, 120, 95, 90, 115, 120, 110, 80];

/// Column widths for `avail` pixels, proportional to the preferred widths. Wider than the preferred
/// total: all grow by the same ratio; narrower: each shrinks toward its minimum at the same rate.
/// The rounding remainder goes to the Status column (index 5).
pub fn layout_columns(base: &[i32], low: &[i32], avail: i32) -> Vec<i32> {
    let total_pref: i32 = base.iter().sum();
    let total_low: i32 = low.iter().sum();
    let target: Vec<f64> = if avail >= total_pref {
        base.iter().map(|&p| p as f64 * avail as f64 / total_pref as f64).collect()
    } else {
        let t = ((avail - total_low) as f64 / (total_pref - total_low).max(1) as f64).max(0.0);
        base.iter().zip(low).map(|(&p, &lo)| lo as f64 + (p - lo) as f64 * t).collect()
    };
    let mut sizes: Vec<i32> = target.iter().zip(low).map(|(&x, &lo)| (x as i32).max(lo)).collect();
    if avail >= total_low && sizes.len() > 5 {
        let sum: i32 = sizes.iter().sum();
        sizes[5] += (avail - sum).max(0);
    }
    sizes
}

/// Apply a name typed in the rename box. Blank, or the GitHub name itself, resets to the original.
/// Returns a status message if the displayed name changed.
pub fn apply_rename(p: &mut Project, typed: &str) -> Option<String> {
    let text = clean_name(typed);
    let original = if p.title.is_empty() { p.repo.clone() } else { p.title.clone() };
    let before = display_name(p);
    p.custom_name = if !text.is_empty() && text != original { Some(text) } else { None };
    let after = display_name(p);
    if after == before {
        None
    } else if p.custom_name.is_some() {
        Some(format!("Renamed to {}.", after))
    } else {
        Some(format!("Name reset to {}.", after))
    }
}

// ---------------------------------------------------------------------------
// Starred repositories ("Sync stars")
// ---------------------------------------------------------------------------
/// A GitHub username (`https://github.com/name` and `@name` are accepted too). None if invalid.
pub fn clean_user(text: &str) -> Option<String> {
    let mut t = text.trim();
    for pre in ["https://", "http://", "www.", "github.com/", "@"] {
        t = t.strip_prefix(pre).unwrap_or(t);
    }
    let t = t.trim_end_matches('/');
    let ok = (1..=39).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !t.starts_with('-');
    if ok { Some(t.to_string()) } else { None }
}

fn repo_info_from_api(r: &Value) -> Option<RepoInfo> {
    let s = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let (owner, repo) = s("full_name").split_once('/').map(|(a, b)| (a.to_string(), b.to_string()))?;
    if !valid_name(&owner) || !valid_name(&repo) {
        return None;
    }
    Some(RepoInfo {
        title: if s("name").is_empty() { repo.clone() } else { s("name") },
        description: s("description"),
        html_url: safe_github_url(r.get("html_url").and_then(|v| v.as_str()), &format!("https://github.com/{}/{}", owner, repo)),
        topics: topics_from(r.get("topics")),
        owner,
        repo,
        host: None,
        kind: None,
    })
}

/// Every repository starred by `user` (or by the token's owner when `user` is blank), newest star first.
pub fn fetch_starred(net: &dyn Net, user: &str, token: &str) -> Result<Vec<RepoInfo>, GitHubError> {
    fetch_starred_with(net, user, token, &mut |_, _| true)
}

/// Like `fetch_starred`, calling `on_page(page, repositories so far)` before each page is read.
/// When it returns false the read stops with `Err(GitHubError::Other("Stopped."))` (a partial
/// star list must not be used: it would make every unread star look unstarred).
pub fn fetch_starred_with(net: &dyn Net, user: &str, token: &str, on_page: &mut dyn FnMut(usize, usize) -> bool) -> Result<Vec<RepoInfo>, GitHubError> {
    let base = if user.is_empty() { "/user/starred".to_string() } else { format!("/users/{}/starred", user) };
    let mut out = Vec::new();
    for page in 1..=MAX_STAR_PAGES {
        if !on_page(page, out.len()) {
            return Err(GitHubError::Other("Stopped.".into()));
        }
        let data = match net.api_get(&format!("{}?per_page=100&page={}", base, page), token) {
            Err(GitHubError::NotFound(_)) if !user.is_empty() => return Err(GitHubError::NotFound(format!("GitHub user \"{}\" was not found.", user))),
            r => r?,
        };
        let items = data.as_array().ok_or_else(|| GitHubError::Other("Unexpected response from GitHub.".into()))?;
        out.extend(items.iter().filter_map(repo_info_from_api));
        if items.len() < 100 {
            break;
        }
    }
    Ok(out)
}

/// "1 project", "3 projects".
pub fn plural(n: usize, word: &str) -> String {
    format!("{} {}{}", n, word, if n == 1 { "" } else { "s" })
}

/// Star (`star` true) or unstar a GitHub repository on the token owner's account. Needs a token
/// that may change stars (fine-grained: Starring, read and write; classic: public_repo or repo).
pub fn set_star(net: &dyn Net, owner: &str, repo: &str, token: &str, star: bool) -> Result<(), GitHubError> {
    if token.trim().is_empty() {
        return Err(GitHubError::Other("No GitHub token. Enter one in Settings (it needs Starring: Read and write).".into()));
    }
    if !valid_name(owner) || !valid_name(repo) {
        return Err(GitHubError::Other("Not a GitHub repository name.".into()));
    }
    let path = format!("/user/starred/{}/{}", owner, repo);
    match net.api_send(if star { "PUT" } else { "DELETE" }, &path, token)? {
        200..=299 => Ok(()),
        401 => Err(GitHubError::Other("GitHub rejected the token (401). Check it in Settings.".into())),
        403 => Err(GitHubError::Other("The token may not change stars (403). On GitHub, give it Starring: Read and write.".into())),
        404 => Err(GitHubError::Other("GitHub says the repository is gone or the token may not change stars (404). On GitHub, give it Starring: Read and write.".into())),
        s if s >= 500 => Err(GitHubError::server_down(s)),
        s => Err(GitHubError::Other(format!("GitHub returned HTTP {}.", s))),
    }
}

/// Keys of the GitHub projects that a two-way star sync has not starred yet: the ones added by
/// hand (Sync stars marks its own as `starred`). Projects on other hosts have no GitHub star.
pub fn unstarred_github(projects: &[Project]) -> Vec<String> {
    projects.iter().filter(|p| p.host.as_deref().map_or(true, str::is_empty) && !p.starred).map(project_key).collect()
}

/// Of the projects with these keys, the GitHub ones as (key, owner, repo): what two-way star sync
/// stars or unstars.
pub fn github_targets(projects: &[Project], keys: &[String]) -> Vec<(String, String, String)> {
    projects
        .iter()
        .filter(|p| p.host.as_deref().map_or(true, str::is_empty) && keys.contains(&project_key(p)))
        .map(|p| (project_key(p), p.owner.clone(), p.repo.clone()))
        .collect()
}

/// How far an update check has got, for the status bar while it runs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CheckProgress {
    pub done: usize,
    pub total: usize,
    pub updates: usize,
    pub errors: usize,
}

impl CheckProgress {
    /// 0-100, rounded down (100 only when every project is done).
    pub fn percent(&self) -> usize {
        (self.done.min(self.total) * 100).checked_div(self.total).unwrap_or(100)
    }

    /// "Checking 124 of 515 (24%) · owner/repo · 3 updates, 1 error so far". `current` is the
    /// project being checked now (left out when empty); the tally only once there is something.
    pub fn text(&self, current: &str) -> String {
        let mut s = format!("Checking {} of {} ({}%)", (self.done + 1).min(self.total), self.total, self.percent());
        if !current.is_empty() {
            s.push_str(&format!(" \u{b7} {}", current));
        }
        let mut parts = Vec::new();
        if self.updates > 0 {
            parts.push(format!("{} update{}", self.updates, if self.updates == 1 { "" } else { "s" }));
        }
        if self.errors > 0 {
            parts.push(format!("{} error{}", self.errors, if self.errors == 1 { "" } else { "s" }));
        }
        if !parts.is_empty() {
            s.push_str(&format!(" \u{b7} {} so far", parts.join(", ")));
        }
        s
    }
}

/// The status bar text while the starred list is read, before page `page` (`so_far` read already).
pub fn star_progress_text(who: &str, page: usize, so_far: usize) -> String {
    if page <= 1 {
        format!("Reading the starred repositories of {} ...", who)
    } else {
        format!("Reading the starred repositories of {}: page {} \u{b7} {} so far", who, page, so_far)
    }
}

/// What a star sync would change.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StarSync {
    /// Starred repositories that are not in the list yet (already capped to the free space).
    pub new: Vec<Project>,
    /// Keys of projects added by an earlier sync that are no longer starred.
    pub unstarred: Vec<String>,
    /// Starred repositories already in the list.
    pub present: usize,
    /// Starred repositories left out because the list would exceed MAX_PROJECTS.
    pub over_cap: usize,
}

pub fn plan_star_sync(existing: &[Project], starred: &[RepoInfo]) -> StarSync {
    let mut keys: std::collections::HashSet<String> = existing.iter().map(project_key).collect();
    let starred_keys: std::collections::HashSet<String> = starred.iter().map(|r| format!("{}/{}", r.owner, r.repo).to_lowercase()).collect();
    let mut plan = StarSync::default();
    plan.unstarred = existing.iter().filter(|p| p.starred && !starred_keys.contains(&project_key(p))).map(project_key).collect();
    // Removing unstarred ones is optional, so they still count against the cap.
    let room = MAX_PROJECTS.saturating_sub(existing.len());
    for r in starred {
        if !keys.insert(format!("{}/{}", r.owner, r.repo).to_lowercase()) {
            plan.present += 1;
            continue;
        }
        if plan.new.len() >= room {
            plan.over_cap += 1;
            continue;
        }
        let raw = json!({
            "owner": r.owner, "repo": r.repo, "title": r.title, "description": r.description,
            "html_url": r.html_url, "include_prereleases": true, "starred": true, "topics": r.topics,
        });
        // fmt and seen_id stay empty: the first check takes the current release as the baseline,
        // so a fresh sync does not flag every repository as "Update available".
        if let Some(p) = normalize_project(&raw) {
            plan.new.push(p);
        }
    }
    plan
}

/// Store the topics from a star sync on the projects already in the list (topics change over
/// time). Returns how many projects got different topics.
pub fn refresh_topics(existing: &mut [Project], starred: &[RepoInfo]) -> usize {
    let by_key: std::collections::HashMap<String, &Vec<String>> = starred.iter().map(|r| (format!("{}/{}", r.owner, r.repo).to_lowercase(), &r.topics)).collect();
    let mut changed = 0;
    for p in existing.iter_mut() {
        if let Some(t) = by_key.get(&project_key(p)) {
            if p.topics != **t {
                p.topics = (*t).clone();
                changed += 1;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests;
