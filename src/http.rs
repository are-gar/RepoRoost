//! HTTPS through WinHTTP: no extra libraries, uses the Windows certificate store and proxy settings.

use crate::winutil::*;
use reporoost_core::{GitHubError, HttpCache, Net};
use serde_json::Value;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicI64, Ordering};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

const MAX_BODY: usize = 8 * 1024 * 1024;

pub struct WinHttpNet {
    session: *mut c_void,
    rate: AtomicI64, // -1 = unknown
    /// When the API limit resets (Unix seconds); 0 = unknown.
    reset: AtomicI64,
    /// ETags and answers of the release lookups (see reporoost-core cache.rs).
    pub cache: HttpCache,
}

// A WinHTTP session handle may be used from several threads.
unsafe impl Send for WinHttpNet {}
unsafe impl Sync for WinHttpNet {}

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

struct Response {
    status: u32,
    remaining: Option<String>,
    reset: Option<String>,
    etag: Option<String>,
    body: Vec<u8>,
}

fn net_error(code: u32) -> GitHubError {
    let why = match code {
        12002 => "the request timed out",
        12007 | 12029 => "cannot reach the server (no internet connection, or it is blocked)",
        12175 | 12157 => "secure connection failed",
        12038 => "certificate error (the server's certificate is not trusted)",
        _ => "request failed",
    };
    GitHubError::Network(format!("Network error: {} (code {}).", why, code))
}

impl WinHttpNet {
    pub fn new() -> Self {
        unsafe {
            let agent = w("RepoRoost");
            let mut s = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
            if s.is_null() {
                s = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, null(), null(), 0);
            }
            if !s.is_null() {
                WinHttpSetTimeouts(s, 15_000, 15_000, 15_000, 15_000);
            }
            WinHttpNet { session: s, rate: AtomicI64::new(-1), reset: AtomicI64::new(0), cache: HttpCache::new() }
        }
    }

    fn query_text(req: *mut c_void, name: &str) -> Option<String> {
        unsafe {
            let n = w(name);
            let mut len: u32 = 0;
            WinHttpQueryHeaders(req, WINHTTP_QUERY_CUSTOM, n.as_ptr(), null_mut(), &mut len, null_mut());
            if len == 0 || len > 4096 {
                return None;
            }
            let mut buf = vec![0u16; (len as usize) / 2 + 2];
            let mut len2 = (buf.len() * 2) as u32;
            if WinHttpQueryHeaders(req, WINHTTP_QUERY_CUSTOM, n.as_ptr(), buf.as_mut_ptr() as *mut c_void, &mut len2, null_mut()) == 0 {
                return None;
            }
            Some(from_wide_buf(&buf))
        }
    }

    /// A GET through the ETag cache: sends If-None-Match when the answer is remembered, and gives
    /// back the remembered body (as a 200) when the server says 304 Not Modified.
    fn get(&self, url: &str, host: &str, port: u16, secure: bool, path: &str, headers: &str) -> Result<Response, GitHubError> {
        let mut h = headers.to_string();
        if let Some(tag) = self.cache.etag(url) {
            h.push_str(&format!("If-None-Match: {}\r\n", tag));
        }
        let mut r = self.request("GET", host, port, secure, path, &h, &[])?;
        let body = String::from_utf8_lossy(&r.body).into_owned();
        let (status, body) = self.cache.finish(url, r.status, r.etag.as_deref(), body);
        r.status = status;
        r.body = body.into_bytes();
        Ok(r)
    }

    /// Read the remembered answers saved by `save_cache` (a missing or bad file = start empty).
    pub fn load_cache(&mut self, path: &std::path::Path) {
        if let Ok(text) = std::fs::read_to_string(path) {
            self.cache = HttpCache::from_json(&text);
        }
    }

    /// Save the remembered answers if they changed.
    pub fn save_cache(&self, path: &std::path::Path) {
        if let Some(text) = self.cache.take_json_if_changed() {
            let mut tmp = path.as_os_str().to_owned();
            tmp.push(".tmp");
            if std::fs::write(&tmp, text.as_bytes()).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }

    fn note_rate(&self, r: &Response) {
        if let Some(n) = r.remaining.as_deref().and_then(|s| s.trim().parse::<i64>().ok()) {
            self.rate.store(n, Ordering::Relaxed);
        }
        if let Some(t) = r.reset.as_deref().and_then(|s| s.trim().parse::<i64>().ok()) {
            self.reset.store(t, Ordering::Relaxed);
        }
    }

    fn request(&self, method: &str, host: &str, port: u16, secure: bool, path: &str, headers: &str, body: &[u8]) -> Result<Response, GitHubError> {
        if self.session.is_null() {
            return Err(GitHubError::Network("Network error: could not start WinHTTP.".into()));
        }
        unsafe {
            let conn = Handle(WinHttpConnect(self.session, w(host).as_ptr(), port, 0));
            if conn.0.is_null() {
                return Err(net_error(GetLastError()));
            }
            let req = Handle(WinHttpOpenRequest(conn.0, w(method).as_ptr(), w(path).as_ptr(), null(), null(), null_mut(), if secure { WINHTTP_FLAG_SECURE } else { 0 }));
            if req.0.is_null() {
                return Err(net_error(GetLastError()));
            }
            let h = w(headers);
            let (data, len) = if body.is_empty() { (null(), 0u32) } else { (body.as_ptr() as *const c_void, body.len() as u32) };
            if WinHttpSendRequest(req.0, h.as_ptr(), u32::MAX, data, len, len, 0) == 0 || WinHttpReceiveResponse(req.0, null_mut()) == 0 {
                return Err(net_error(GetLastError()));
            }
            let mut status: u32 = 0;
            let mut size = 4u32;
            if WinHttpQueryHeaders(req.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(), &mut status as *mut u32 as *mut c_void, &mut size, null_mut()) == 0 {
                return Err(net_error(GetLastError()));
            }
            let remaining = Self::query_text(req.0, "X-RateLimit-Remaining");
            let reset = Self::query_text(req.0, "X-RateLimit-Reset");
            let etag = Self::query_text(req.0, "ETag");
            let mut body = Vec::new();
            let mut chunk = vec![0u8; 16 * 1024];
            loop {
                let mut read = 0u32;
                if WinHttpReadData(req.0, chunk.as_mut_ptr() as *mut c_void, chunk.len() as u32, &mut read) == 0 {
                    return Err(net_error(GetLastError()));
                }
                if read == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..read as usize]);
                if body.len() > MAX_BODY {
                    return Err(GitHubError::Other("The server's answer was too large.".into()));
                }
            }
            Ok(Response { status, remaining, reset, etag, body })
        }
    }
}

impl Drop for WinHttpNet {
    fn drop(&mut self) {
        if !self.session.is_null() {
            unsafe { WinHttpCloseHandle(self.session) };
        }
    }
}

impl Net for WinHttpNet {
    fn api_get(&self, path: &str, token: &str) -> Result<Value, GitHubError> {
        let mut headers = String::from("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\nUser-Agent: RepoRoost\r\n");
        if !token.is_empty() {
            headers.push_str(&format!("Authorization: Bearer {}\r\n", token));
        }
        let url = format!("https://api.github.com{}", path);
        let r = self.get(&url, "api.github.com", INTERNET_DEFAULT_HTTPS_PORT as u16, true, path, &headers)?;
        self.note_rate(&r);
        match r.status {
            200..=299 => serde_json::from_slice(&r.body).map_err(|_| GitHubError::Other("Unexpected response from GitHub.".into())),
            403 | 429 if r.remaining.as_deref().map(str::trim) == Some("0") => {
                self.rate.store(0, Ordering::Relaxed);
                let when = r.reset.as_deref().and_then(|s| s.trim().parse::<i64>().ok()).map(local_hhmm).filter(|s| !s.is_empty());
                let when = when.map(|t| format!(" Resets at {}.", t)).unwrap_or_default();
                Err(GitHubError::RateLimit(format!("GitHub API rate limit reached.{} Add a token in Settings for a higher limit.", when)))
            }
            404 => Err(GitHubError::not_found()),
            401 => Err(GitHubError::Other("GitHub rejected the token (401). Check it in Settings.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("GitHub returned HTTP {}.", s))),
        }
    }

    fn feed_get(&self, owner: &str, repo: &str) -> Result<String, GitHubError> {
        let path = format!("/{}/{}/releases.atom", owner, repo);
        let url = format!("https://github.com{}", path);
        let r = self.get(&url, "github.com", INTERNET_DEFAULT_HTTPS_PORT as u16, true, &path, "User-Agent: RepoRoost\r\nAccept: application/atom+xml, application/xml;q=0.9, */*;q=0.8\r\n")?;
        match r.status {
            200..=299 => Ok(String::from_utf8_lossy(&r.body).into_owned()),
            404 => Err(GitHubError::not_found()),
            429 => Err(GitHubError::Other("GitHub is rate-limiting the release feed (429). Try again later.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("Release feed returned HTTP {}.", s))),
        }
    }

    fn http_json(&self, url: &str) -> Result<Value, GitHubError> {
        let (secure, host, port, path) = split_url(url).ok_or_else(|| GitHubError::Other("Not a valid web address.".into()))?;
        let r = self.get(url, &host, port, secure, &path, "Accept: application/json\r\nUser-Agent: RepoRoost\r\n")?;
        match r.status {
            200..=299 => serde_json::from_slice(&r.body)
                .map_err(|_| GitHubError::Other("Unexpected answer (not JSON). This does not look like a GitLab or Gitea/Forgejo server.".into())),
            404 => Err(GitHubError::not_found()),
            401 | 403 => Err(GitHubError::Other(format!(
                "The server asks for a sign-in (HTTP {}). Only public repositories work, and tokens are not supported for this host.",
                r.status
            ))),
            429 => Err(GitHubError::Other("The server is rate-limiting requests (429). Try again later.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("The server returned HTTP {}.", s))),
        }
    }

    fn rate_remaining(&self) -> Option<i64> {
        let v = self.rate.load(Ordering::Relaxed);
        if v < 0 { None } else { Some(v) }
    }

    fn rate_reset(&self) -> Option<i64> {
        let v = self.reset.load(Ordering::Relaxed);
        if v <= 0 { None } else { Some(v) }
    }

    fn api_post(&self, path: &str, token: &str, body: &str) -> Result<Value, GitHubError> {
        if token.is_empty() {
            return Err(GitHubError::Other("GraphQL needs a token.".into()));
        }
        let headers = format!(
            "Accept: application/json\r\nContent-Type: application/json\r\nUser-Agent: RepoRoost\r\nAuthorization: Bearer {}\r\n",
            token
        );
        let r = self.request("POST", "api.github.com", INTERNET_DEFAULT_HTTPS_PORT as u16, true, path, &headers, body.as_bytes())?;
        self.note_rate(&r);
        match r.status {
            200..=299 => serde_json::from_slice(&r.body).map_err(|_| GitHubError::Other("Unexpected response from GitHub.".into())),
            403 | 429 if r.remaining.as_deref().map(str::trim) == Some("0") => Err(GitHubError::RateLimit("GitHub GraphQL rate limit reached.".into())),
            401 => Err(GitHubError::Other("GitHub rejected the token (401). Check it in Settings.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("GitHub returned HTTP {}.", s))),
        }
    }

    fn api_send(&self, method: &str, path: &str, token: &str) -> Result<u32, GitHubError> {
        if method != "PUT" && method != "DELETE" {
            return Err(GitHubError::Other("Not supported.".into()));
        }
        let headers = format!(
            "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\nUser-Agent: RepoRoost\r\nContent-Length: 0\r\nAuthorization: Bearer {}\r\n",
            token
        );
        let r = self.request(method, "api.github.com", INTERNET_DEFAULT_HTTPS_PORT as u16, true, path, &headers, &[])?;
        self.note_rate(&r);
        Ok(r.status)
    }
}

/// "https://host:3000/path?q" -> (secure, host, port, "/path?q")
fn split_url(url: &str) -> Option<(bool, String, u16, String)> {
    let (secure, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return None;
    };
    let end = rest.find('/').unwrap_or(rest.len());
    let hostport = &rest[..end];
    let path = if end < rest.len() { &rest[end..] } else { "/" };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok()?),
        None => (hostport, if secure { 443 } else { 80 }),
    };
    if host.is_empty() {
        return None;
    }
    Some((secure, host.to_string(), port, path.to_string()))
}
