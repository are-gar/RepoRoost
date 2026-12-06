//! Release notes, read when asked for (never stored in projects.json). No Windows code here
//! (unit-tested in tests.rs).

use crate::*;
use serde_json::Value;

/// At most this many characters of notes are shown.
pub const MAX_NOTES: usize = 40_000;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReleaseNotes {
    /// The release's name (or its tag).
    pub title: String,
    pub tag: String,
    /// "YYYY-MM-DD" or "".
    pub published: String,
    /// The release page.
    pub url: String,
    /// The notes as plain text (see `notes_text`); "" if the release has none.
    pub text: String,
    /// Downloads: (file name, size in bytes or 0 if unknown).
    pub assets: Vec<(String, u64)>,
}

impl ReleaseNotes {
    /// Everything as one text for a dialog: the notes, then the downloads.
    pub fn display(&self) -> String {
        let mut s = String::new();
        if !self.published.is_empty() {
            s.push_str(&format!("Published {}\n\n", self.published));
        }
        if self.text.trim().is_empty() {
            s.push_str("This release has no notes.");
        } else {
            s.push_str(self.text.trim());
        }
        if !self.assets.is_empty() {
            s.push_str("\n\nDownloads:\n");
            for (name, size) in self.assets.iter().take(60) {
                if *size > 0 {
                    s.push_str(&format!("\u{2022} {} ({})\n", name, size_text(*size)));
                } else {
                    s.push_str(&format!("\u{2022} {}\n", name));
                }
            }
            if self.assets.len() > 60 {
                s.push_str(&format!("\u{2022} \u{2026} and {} more\n", self.assets.len() - 60));
            }
        }
        s.trim_end().to_string()
    }
}

/// "12.4 MB", "830 KB", "512 bytes".
pub fn size_text(n: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if n >= 1024 * 1024 {
        format!("{:.1} MB", n as f64 / MB)
    } else if n >= 1024 {
        format!("{} KB", n / 1024)
    } else {
        format!("{} bytes", n)
    }
}

/// Remove `<...>` tags and `<!-- -->` comments; `<br>`, `</p>`, `</li>`, `</h*>` become line breaks
/// and `<li>` a bullet.
fn strip_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(stripped) = rest.strip_prefix("<!--") {
            rest = stripped.find("-->").map_or("", |e| &stripped[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else {
            out.push_str(rest);
            rest = "";
            break;
        };
        let tag = rest[1..end].trim().to_lowercase();
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let looks_like_tag = !name.is_empty() && tag.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '/');
        if !looks_like_tag {
            out.push('<'); // "a < b" in plain text
            rest = &rest[1..];
            continue;
        }
        match name.as_str() {
            "br" | "p" | "div" | "tr" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "summary" | "details" | "pre" => out.push('\n'),
            "li" if !tag.starts_with('/') => out.push_str("\n\u{2022} "),
            _ => {}
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

/// `[text](url)` -> text, `![alt](url)` -> "" (images say nothing in plain text).
fn strip_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let image = b[i] == '!' && b.get(i + 1) == Some(&'[');
        if b[i] == '[' || image {
            let start = if image { i + 2 } else { i + 1 };
            if let Some(close) = (start..b.len()).find(|&j| b[j] == ']' || b[j] == '\n') {
                if b[close] == ']' && b.get(close + 1) == Some(&'(') {
                    if let Some(paren) = (close + 2..b.len()).find(|&j| b[j] == ')' || b[j] == '\n') {
                        if b[paren] == ')' {
                            if !image {
                                out.extend(&b[start..close]);
                            }
                            i = paren + 1;
                            continue;
                        }
                    }
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// Release notes (Markdown, often with some HTML) as readable plain text: headings without `#`,
/// bullets as •, no emphasis markers, links as their text, no images, HTML tags or comments; at most
/// two blank lines in a row and MAX_NOTES characters.
pub fn notes_text(md: &str) -> String {
    let text = strip_html(&md.replace("\r\n", "\n").replace('\r', "\n"));
    let text = strip_links(&text);
    let mut lines: Vec<String> = Vec::new();
    let mut in_code = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            lines.push(format!("    {}", line));
            continue;
        }
        let indent = line.len() - t.len();
        let mut l = t.to_string();
        if l.starts_with('#') {
            l = l.trim_start_matches('#').trim().to_string();
        } else if let Some(rest) = l.strip_prefix("* ").or_else(|| l.strip_prefix("- ")).or_else(|| l.strip_prefix("+ ")) {
            l = format!("{}\u{2022} {}", " ".repeat(indent.min(8)), rest.trim_start());
        } else if l.chars().all(|c| c == '-' || c == '=' || c == '*' || c == '_') && l.len() >= 3 {
            l = String::new(); // a horizontal rule
        } else if let Some(rest) = l.strip_prefix("> ") {
            l = format!("\u{2502} {}", rest);
        }
        for m in ["**", "__", "~~", "`"] {
            l = l.replace(m, "");
        }
        lines.push(decode_basic_entities(&l));
    }
    let mut out = String::new();
    let mut blanks = 0;
    for l in lines {
        if l.trim().is_empty() {
            blanks += 1;
            if blanks > 1 || out.is_empty() {
                continue;
            }
        } else {
            blanks = 0;
        }
        out.push_str(&l);
        out.push('\n');
    }
    let out = out.trim_end().to_string();
    if out.chars().count() > MAX_NOTES {
        out.chars().take(MAX_NOTES).collect::<String>() + "\n\u{2026}"
    } else {
        out
    }
}

fn decode_basic_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

fn notes_from_json(r: &Value, body_key: &str, fallback_url: &str, base: &str, tag: &str) -> ReleaseNotes {
    let s = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let mut assets: Vec<(String, u64)> = Vec::new();
    if let Some(a) = r.get("assets").and_then(|a| a.as_array()) {
        // GitHub and Gitea: a list of files
        for x in a {
            let name = x.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if !name.is_empty() {
                assets.push((name.chars().take(200).collect(), x.get("size").and_then(|v| v.as_u64()).unwrap_or(0)));
            }
        }
    } else if let Some(links) = r.get("assets").and_then(|a| a.get("links")).and_then(|l| l.as_array()) {
        // GitLab: links (no sizes)
        for x in links {
            let name = x.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if !name.is_empty() {
                assets.push((name.chars().take(200).collect(), 0));
            }
        }
    }
    let when = [s("published_at"), s("released_at"), s("created_at")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    let name = s("name");
    ReleaseNotes {
        title: if name.is_empty() { tag.to_string() } else { name },
        tag: tag.to_string(),
        published: when.chars().take(10).collect(),
        url: safe_url(r.get("html_url").and_then(|v| v.as_str()), base, fallback_url),
        text: notes_text(&s(body_key)),
        assets,
    }
}

/// The notes from a GitHub release feed (used when the API is rate-limited): the `<content>` of the
/// entry for `tag`.
pub fn notes_from_feed(body: &str, tag: &str, fallback_url: &str) -> Option<ReleaseNotes> {
    let marker = format!("/releases/tag/{}\"", url_quote(tag));
    let marker2 = format!("/releases/tag/{}\"", tag);
    let mut from = 0;
    while let Some(i) = body[from..].find("<entry") {
        let start = from + i;
        let end = body[start..].find("</entry>").map_or(body.len(), |e| start + e);
        let entry = &body[start..end];
        if entry.contains(&marker) || entry.contains(&marker2) {
            let get = |name: &str| -> String {
                let open = format!("<{}", name);
                let Some(a) = entry.find(&open) else { return String::new() };
                let Some(gt) = entry[a..].find('>') else { return String::new() };
                let close = format!("</{}>", name);
                let Some(e) = entry[a + gt + 1..].find(&close) else { return String::new() };
                entry[a + gt + 1..a + gt + 1 + e].to_string()
            };
            // the content is escaped HTML: unescape once, then make it text
            let html = decode_basic_entities(&get("content"));
            let title = decode_basic_entities(get("title").trim());
            return Some(ReleaseNotes {
                title: if title.is_empty() { tag.to_string() } else { title },
                tag: tag.to_string(),
                published: get("updated").chars().take(10).collect(),
                url: fallback_url.to_string(),
                text: notes_text(&html),
                assets: Vec::new(),
            });
        }
        from = end.max(start + 6);
    }
    None
}

/// Read the notes of the project's current release.
pub fn fetch_release_notes(net: &dyn Net, p: &Project, token: &str) -> Result<ReleaseNotes, GitHubError> {
    let latest = p.latest.as_ref().ok_or_else(|| GitHubError::NoReleases("This project has no release yet.".into()))?;
    let base = project_base(p);
    let page = safe_url(Some(&latest.url), &base, &release_page(p));
    if latest.source == "tag" {
        return Ok(ReleaseNotes {
            title: latest.tag.clone(),
            tag: latest.tag.clone(),
            url: page,
            text: "This version is a git tag, not a release, so it has no release notes.".into(),
            ..Default::default()
        });
    }
    let tag = latest.tag.clone();
    if tag.is_empty() {
        return Err(GitHubError::Other("The current release has no tag name, so its notes cannot be looked up.".into()));
    }
    match (p.host.as_deref().filter(|h| !h.is_empty()), p.kind.as_deref()) {
        (None, _) => {
            let path = format!("/repos/{}/{}/releases/tags/{}", p.owner, p.repo, url_quote(&tag));
            match net.api_get(&path, token) {
                Ok(v) => Ok(notes_from_json(&v, "body", &page, "https://github.com", &tag)),
                Err(GitHubError::RateLimit(m)) => {
                    // the feed carries the notes too, and costs no API call
                    let body = net.feed_get(&p.owner, &p.repo)?;
                    notes_from_feed(&body, &tag, &page).ok_or(GitHubError::RateLimit(m))
                }
                Err(e) => Err(e),
            }
        }
        (Some(host), kind) => {
            let kind = kind.unwrap_or("gitea");
            let path: Vec<String> = format!("{}/{}", p.owner, p.repo).split('/').map(String::from).collect();
            let base = host_base(host);
            let tail = if kind == "gitea" { format!("/releases/tags/{}", url_quote(&tag)) } else { format!("/releases/{}", url_quote(&tag)) };
            let url = if kind == "gitea" {
                format!("{}/api/v1/repos/{}{}", base, path.iter().map(|x| url_quote(x)).collect::<Vec<_>>().join("/"), tail)
            } else {
                format!("{}/api/v4/projects/{}{}", base, url_quote(&path.join("/")), tail)
            };
            let v = net.http_json(&url)?;
            let key = if kind == "gitea" { "body" } else { "description" };
            Ok(notes_from_json(&v, key, &page, &base, &tag))
        }
    }
}
