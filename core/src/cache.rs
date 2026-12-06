//! Conditional requests (ETag / If-None-Match) for the release lookups. No Windows code here
//! (unit-tested in tests.rs).
//!
//! Every release lookup a check makes (GitHub's release feed and API, GitLab / Gitea release lists)
//! is remembered with the ETag the server sent. The next check sends that ETag back; when nothing
//! changed the server answers `304 Not Modified` with no body, and the remembered answer is used.
//! GitHub does not count a 304 against the API rate limit, so a check of an unchanged list costs
//! (almost) no API calls.
//!
//! Only the fields the release lookup reads are kept (no release notes, assets or authors), so the
//! cache stays small: about 1-2 MB for a list of 500 projects. It is saved next to projects.json
//! (Windows) or in the app's private storage (Android); losing it only costs one full check.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// At most this many bytes of remembered answers (the least recently used go first).
pub const CACHE_MAX_BYTES: usize = 8 * 1024 * 1024;
/// At most this many remembered answers.
pub const CACHE_MAX_ENTRIES: usize = 8000;
/// Answers larger than this (after trimming) are not remembered.
const CACHE_MAX_ENTRY: usize = 256 * 1024;

/// Which answers are remembered, and how they are trimmed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CacheKind {
    /// A GitHub releases.atom feed: only the first entry's id, title, date and link are kept.
    Feed,
    /// A JSON list of releases or tags (or one release): only the fields the lookup reads.
    Json,
}

/// Is the answer at `url` one the cache keeps? Release lookups only: not the starred list, repository
/// details or release notes (those are read once, when needed).
pub fn cache_kind(url: &str) -> Option<CacheKind> {
    if url.starts_with("https://github.com/") && url.ends_with("/releases.atom") {
        return Some(CacheKind::Feed);
    }
    if url.contains("/releases/tags/") || url.contains("/starred") {
        return None;
    }
    let path = url.split('?').next().unwrap_or(url);
    let api_list = path.ends_with("/releases") || path.ends_with("/releases/latest") || path.ends_with("/tags");
    if api_list && (url.starts_with("https://") || url.starts_with("http://")) {
        Some(CacheKind::Json)
    } else {
        None
    }
}

/// The fields of a release (or tag) object that the release lookup reads.
const KEEP: [&str; 15] = [
    "id", "tag_name", "name", "published_at", "created_at", "released_at", "html_url", "prerelease", "draft",
    "upcoming_release", "_links", "commit", "url", "self", "sha",
];

fn trim_value(v: &Value, depth: usize) -> Value {
    match v {
        Value::Array(a) if depth == 0 => Value::Array(a.iter().map(|x| trim_value(x, depth + 1)).collect()),
        Value::Object(o) if depth <= 3 => {
            let mut out = serde_json::Map::new();
            for (k, x) in o {
                if KEEP.contains(&k.as_str()) {
                    out.insert(k.clone(), if x.is_object() { trim_value(x, depth + 1) } else { x.clone() });
                }
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// A JSON answer with only the fields the release lookup reads; None if it is not JSON.
pub fn compact_json(body: &str) -> Option<String> {
    let v: Value = serde_json::from_str(body.trim_start_matches('\u{feff}')).ok()?;
    serde_json::to_string(&trim_value(&v, 0)).ok()
}

/// The raw text of element `<name ...>...</name>` (or a self-closed one) in `hay`, tags included.
fn raw_element<'a>(hay: &'a str, name: &str) -> Option<&'a str> {
    let open = format!("<{}", name);
    let mut from = 0;
    while let Some(i) = hay[from..].find(&open) {
        let at = from + i;
        let next = hay[at + open.len()..].chars().next()?;
        if next == '>' || next == '/' || next.is_whitespace() {
            let gt = hay[at..].find('>')? + at;
            if hay[..gt].ends_with('/') {
                return Some(&hay[at..=gt]);
            }
            let close = format!("</{}>", name);
            let end = hay[gt..].find(&close)? + gt + close.len();
            return Some(&hay[at..end]);
        }
        from = at + open.len();
    }
    None
}

/// A release feed reduced to its first entry's id, title, updated date and links: all that
/// `parse_feed` reads. A feed without entries stays an empty feed.
pub fn compact_feed(body: &str) -> String {
    let Some(start) = body.find("<entry") else { return "<feed></feed>".to_string() };
    let end = body[start..].find("</entry>").map_or(body.len(), |e| start + e + "</entry>".len());
    let entry = &body[start..end];
    let mut out = String::from("<feed><entry>");
    for name in ["id", "title", "updated"] {
        if let Some(e) = raw_element(entry, name) {
            out.push_str(e);
        }
    }
    // every <link .../> (the alternate one is picked by parse_feed)
    let mut from = 0;
    while let Some(i) = entry[from..].find("<link") {
        let at = from + i;
        let Some(gt) = entry[at..].find('>') else { break };
        out.push_str(&entry[at..=at + gt]);
        from = at + gt + 1;
    }
    out.push_str("</entry></feed>");
    out
}

fn compact(kind: CacheKind, body: &str) -> Option<String> {
    match kind {
        CacheKind::Feed => Some(compact_feed(body)),
        CacheKind::Json => compact_json(body),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    etag: String,
    body: String,
    /// Higher = used more recently.
    #[serde(default)]
    used: u64,
}

#[derive(Default)]
struct Inner {
    map: HashMap<String, Entry>,
    bytes: usize,
    tick: u64,
    dirty: bool,
}

/// Remembered answers by URL, shared by the threads of a check.
#[derive(Default)]
pub struct HttpCache {
    inner: Mutex<Inner>,
    hits: AtomicUsize,
}

fn entry_size(url: &str, e: &Entry) -> usize {
    url.len() + e.etag.len() + e.body.len() + 32
}

impl HttpCache {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The ETag remembered for `url`, to send as If-None-Match.
    pub fn etag(&self, url: &str) -> Option<String> {
        cache_kind(url)?;
        self.lock().map.get(url).map(|e| e.etag.clone())
    }

    /// How many answers came from the cache (304) since the last `take_hits`.
    pub fn take_hits(&self) -> usize {
        self.hits.swap(0, Ordering::Relaxed)
    }

    /// What the server answered for `url` (status, its ETag header, body) -> the body the caller
    /// should use, with status 200 for a 304 that the cache can answer. Remembers new answers.
    pub fn finish(&self, url: &str, status: u32, etag: Option<&str>, body: String) -> (u32, String) {
        let Some(kind) = cache_kind(url) else { return (status, body) };
        let mut g = self.lock();
        if status == 304 {
            g.tick += 1;
            let tick = g.tick;
            if let Some(e) = g.map.get_mut(url) {
                e.used = tick;
                self.hits.fetch_add(1, Ordering::Relaxed);
                return (200, e.body.clone());
            }
            return (status, body); // a 304 we cannot answer (cache lost): the caller reports it
        }
        if !(200..300).contains(&status) {
            return (status, body);
        }
        let Some(small) = compact(kind, &body) else { return (status, body) };
        match etag.map(str::trim).filter(|t| !t.is_empty() && t.len() < 200) {
            Some(tag) if small.len() <= CACHE_MAX_ENTRY => {
                g.tick += 1;
                let e = Entry { etag: tag.to_string(), body: small.clone(), used: g.tick };
                let size = entry_size(url, &e);
                if let Some(old) = g.map.insert(url.to_string(), e) {
                    g.bytes -= entry_size(url, &old).min(g.bytes);
                }
                g.bytes += size;
                g.dirty = true;
                Self::evict(&mut g);
            }
            _ => {
                if let Some(old) = g.map.remove(url) {
                    g.bytes -= entry_size(url, &old).min(g.bytes);
                    g.dirty = true;
                }
            }
        }
        (status, small)
    }

    fn evict(g: &mut Inner) {
        if g.bytes <= CACHE_MAX_BYTES && g.map.len() <= CACHE_MAX_ENTRIES {
            return;
        }
        let mut by_age: Vec<(u64, String)> = g.map.iter().map(|(k, e)| (e.used, k.clone())).collect();
        by_age.sort();
        for (_, k) in by_age {
            if g.bytes <= CACHE_MAX_BYTES * 9 / 10 && g.map.len() <= CACHE_MAX_ENTRIES * 9 / 10 {
                break;
            }
            if let Some(e) = g.map.remove(&k) {
                g.bytes -= entry_size(&k, &e).min(g.bytes);
            }
        }
    }

    /// How many answers are remembered.
    pub fn len(&self) -> usize {
        self.lock().map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The cache as JSON for saving, or None if nothing changed since the last call.
    pub fn take_json_if_changed(&self) -> Option<String> {
        let mut g = self.lock();
        if !g.dirty {
            return None;
        }
        g.dirty = false;
        serde_json::to_string(&serde_json::json!({ "version": 1, "entries": g.map })).ok()
    }

    /// A cache read back from `take_json_if_changed` text; empty if the text is unusable.
    pub fn from_json(text: &str) -> Self {
        let c = HttpCache::new();
        let v: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(_) => return c,
        };
        if v.get("version").and_then(|x| x.as_u64()) != Some(1) {
            return c;
        }
        let map: HashMap<String, Entry> = v.get("entries").cloned().and_then(|e| serde_json::from_value(e).ok()).unwrap_or_default();
        {
            let mut g = c.lock();
            for (k, e) in map {
                if cache_kind(&k).is_none() || e.body.len() > CACHE_MAX_ENTRY {
                    continue;
                }
                g.tick = g.tick.max(e.used);
                g.bytes += entry_size(&k, &e);
                g.map.insert(k, e);
            }
            Self::evict(&mut g);
            g.dirty = false;
        }
        c
    }
}
