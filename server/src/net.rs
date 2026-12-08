//! The server's `Net`: blocking HTTPS with ureq (rustls), through the shared ETag cache. Same
//! answers and messages as the Windows (WinHTTP) and Android (Java) implementations.

use reporoost_core::*;
use serde_json::Value;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct UreqNet {
    agent: ureq::Agent,
    /// API calls left (-1 = unknown).
    rate: AtomicI64,
    /// When the API limit resets (Unix seconds); 0 = unknown.
    reset_at: AtomicI64,
    pub cache: Arc<HttpCache>,
}

struct Resp {
    status: u32,
    remaining: Option<i64>,
    body: String,
    etag: Option<String>,
}

impl UreqNet {
    pub fn new(cache: Arc<HttpCache>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout(Duration::from_secs(45))
            .user_agent(&format!("RepoRoost-server/{}", env!("CARGO_PKG_VERSION")))
            .build();
        UreqNet { agent, rate: AtomicI64::new(-1), reset_at: AtomicI64::new(0), cache }
    }

    fn request(&self, method: &str, url: &str, headers: &[(&str, String)], body: Option<&str>) -> Result<Resp, GitHubError> {
        let mut req = self.agent.request(method, url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        let res = match body {
            Some(b) => req.send_string(b),
            None => req.call(),
        };
        let r = match res {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(t)) => return Err(GitHubError::Network(format!("Network error: {}.", t))),
        };
        let status = r.status() as u32;
        let remaining = r.header("x-ratelimit-remaining").and_then(|v| v.trim().parse().ok());
        if let Some(t) = r.header("x-ratelimit-reset").and_then(|v| v.trim().parse::<i64>().ok()) {
            self.reset_at.store(t, Ordering::SeqCst);
        }
        let etag = r.header("etag").map(String::from);
        let body = r.into_string().map_err(|e| GitHubError::Network(format!("Network error while reading the answer: {}.", e)))?;
        if let Some(n) = remaining {
            self.rate.store(n, Ordering::SeqCst);
        }
        Ok(Resp { status, remaining, body, etag })
    }

    /// A GET through the ETag cache (If-None-Match; a 304 gives back the remembered body as a 200).
    fn get(&self, url: &str, mut headers: Vec<(&str, String)>) -> Result<Resp, GitHubError> {
        if let Some(tag) = self.cache.etag(url) {
            headers.push(("If-None-Match", tag));
        }
        let mut r = self.request("GET", url, &headers, None)?;
        let (status, body) = self.cache.finish(url, r.status, r.etag.as_deref(), std::mem::take(&mut r.body));
        r.status = status;
        r.body = body;
        Ok(r)
    }

    fn reset_text(&self) -> String {
        match self.reset_at.load(Ordering::SeqCst) {
            t if t > 0 => format!(" Resets at {}.", crate::local_hhmm(t)),
            _ => String::new(),
        }
    }
}

fn api_headers(token: &str) -> Vec<(&'static str, String)> {
    let mut h = vec![("Accept", "application/vnd.github+json".to_string()), ("X-GitHub-Api-Version", "2022-11-28".to_string())];
    if !token.is_empty() {
        h.push(("Authorization", format!("Bearer {}", token)));
    }
    h
}

impl Net for UreqNet {
    fn api_get(&self, path: &str, token: &str) -> Result<Value, GitHubError> {
        let r = self.get(&format!("https://api.github.com{}", path), api_headers(token))?;
        match r.status {
            200..=299 => serde_json::from_str(&r.body).map_err(|_| GitHubError::Other("Unexpected response from GitHub.".into())),
            403 | 429 if r.remaining == Some(0) => {
                self.rate.store(0, Ordering::SeqCst);
                Err(GitHubError::RateLimit(format!("GitHub API rate limit reached.{} Add a token for a higher limit.", self.reset_text())))
            }
            404 => Err(GitHubError::not_found()),
            401 => Err(GitHubError::Other("GitHub rejected the token (401). Check the token file on the server.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("GitHub returned HTTP {}.", s))),
        }
    }

    fn feed_get(&self, owner: &str, repo: &str) -> Result<String, GitHubError> {
        let url = format!("https://github.com/{}/{}/releases.atom", owner, repo);
        let r = self.get(&url, vec![("Accept", "application/atom+xml, application/xml;q=0.9, */*;q=0.8".into())])?;
        match r.status {
            200..=299 => Ok(r.body),
            404 => Err(GitHubError::not_found()),
            429 => Err(GitHubError::Other("GitHub is rate-limiting the release feed (429). Try again later.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("Release feed returned HTTP {}.", s))),
        }
    }

    fn http_json(&self, url: &str) -> Result<Value, GitHubError> {
        if !url.starts_with("https://") && !url.starts_with("http://") {
            return Err(GitHubError::Other("Not a valid web address.".into()));
        }
        let r = self.get(url, vec![("Accept", "application/json".into())])?;
        match r.status {
            200..=299 => serde_json::from_str(&r.body)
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
        let v = self.rate.load(Ordering::SeqCst);
        if v < 0 { None } else { Some(v) }
    }

    fn rate_reset(&self) -> Option<i64> {
        let v = self.reset_at.load(Ordering::SeqCst);
        if v <= 0 { None } else { Some(v) }
    }

    fn api_post(&self, path: &str, token: &str, body: &str) -> Result<Value, GitHubError> {
        if token.is_empty() {
            return Err(GitHubError::Other("GraphQL needs a token.".into()));
        }
        let headers = vec![("Accept", "application/json".to_string()), ("Content-Type", "application/json".to_string()), ("Authorization", format!("Bearer {}", token))];
        let r = self.request("POST", &format!("https://api.github.com{}", path), &headers, Some(body))?;
        match r.status {
            200..=299 => serde_json::from_str(&r.body).map_err(|_| GitHubError::Other("Unexpected response from GitHub.".into())),
            403 | 429 if r.remaining == Some(0) => Err(GitHubError::RateLimit("GitHub GraphQL rate limit reached.".into())),
            401 => Err(GitHubError::Other("GitHub rejected the token (401). Check the token file on the server.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("GitHub returned HTTP {}.", s))),
        }
    }
}
