//! The update check engine: GraphQL batches for GitHub (with a token), several requests at once
//! for everything else, and picking up a check that hit the rate limit. No Windows code here
//! (unit-tested in tests.rs).
//!
//! 1. With a token, GitHub projects are asked for 50 at a time through GitHub's GraphQL API: a list
//!    of 500 takes about 10 requests instead of 500 or more. Anything GraphQL cannot answer the same
//!    way the REST lookup would (renamed or missing repositories, repositories with tags but no
//!    releases) is left to step 2, so results never depend on which path was taken.
//! 2. The rest is checked by a few workers at once (each request still goes through `Net`, so the
//!    ETag cache applies).
//! 3. When the rate limit is reached the check stops; the projects it did not reach are remembered
//!    with the time the limit resets, and the app checks them then (see `plan_resume`).

use crate::*;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

/// GitHub repositories per GraphQL request.
pub const GRAPHQL_BATCH: usize = 50;
/// Requests a check makes at the same time.
pub const CHECK_WORKERS: usize = 6;

/// One project to check (what `fetch_latest_for` needs), independent of the list so a check can
/// run on another thread.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckItem {
    pub key: String,
    /// "" = github.com
    pub host: String,
    pub kind: Option<String>,
    pub owner: String,
    pub repo: String,
    pub include_pre: bool,
}

impl CheckItem {
    pub fn from_project(p: &Project) -> Self {
        CheckItem {
            key: project_key(p),
            host: p.host.clone().unwrap_or_default(),
            kind: p.kind.clone(),
            owner: p.owner.clone(),
            repo: p.repo.clone(),
            include_pre: p.include_prereleases,
        }
    }

    pub fn is_github(&self) -> bool {
        self.host.is_empty()
    }
}

pub type CheckResult = Result<Option<Release>, GitHubError>;

// ---------------------------------------------------------------------------
// GraphQL
// ---------------------------------------------------------------------------
fn gql_string(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

/// The GraphQL query for these repositories (owner, repo); repository i is aliased `r{i}`.
pub fn graphql_query(items: &[(String, String)]) -> String {
    let mut q = String::from("query{rateLimit{remaining resetAt}");
    for (i, (owner, repo)) in items.iter().enumerate() {
        q.push_str(&format!(
            " r{}:repository(owner:{},name:{}){{nameWithOwner latestRelease{{...R}} releases(first:10,orderBy:{{field:CREATED_AT,direction:DESC}}){{nodes{{...R isDraft}}}}}}",
            i,
            gql_string(owner),
            gql_string(repo)
        ));
    }
    q.push_str("} fragment R on Release{databaseId tagName name publishedAt createdAt url isPrerelease}");
    q
}

fn gql_release(v: &Value) -> Option<Release> {
    let o = v.as_object()?;
    let s = |k: &str| o.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let tag = s("tagName");
    if tag.is_empty() {
        return None;
    }
    let published = if s("publishedAt").is_empty() { s("createdAt") } else { s("publishedAt") };
    Some(Release {
        id: o.get("databaseId").and_then(|x| x.as_i64()).map(Id::Int).unwrap_or_else(|| Id::Str(tag.clone())),
        name: s("name"),
        published_at: published,
        url: s("url"),
        prerelease: o.get("isPrerelease").and_then(|x| x.as_bool()).unwrap_or(false),
        source: "release".into(),
        tag,
    })
}

/// What one repository's GraphQL answer says, or None when the REST lookup must decide (missing,
/// renamed, or no release at all, where REST falls back to the newest git tag).
pub fn graphql_pick(node: &Value, owner: &str, repo: &str, include_pre: bool) -> Option<Release> {
    let o = node.as_object()?;
    let name = o.get("nameWithOwner").and_then(|x| x.as_str())?;
    if !name.eq_ignore_ascii_case(&format!("{}/{}", owner, repo)) {
        return None; // renamed or moved: REST follows the redirect and the list follows it
    }
    let newest = || {
        o.get("releases")?.get("nodes")?.as_array()?.iter().find(|r| !r.get("isDraft").and_then(|d| d.as_bool()).unwrap_or(false)).and_then(gql_release)
    };
    if !include_pre {
        if let Some(r) = o.get("latestRelease").filter(|v| !v.is_null()).and_then(gql_release) {
            return Some(r);
        }
    }
    newest()
}

/// Ask GitHub's GraphQL API about these repositories (owner, repo, include pre-releases). One entry
/// per item: Some(release) when GraphQL answered it, None when it must be checked the usual way.
pub fn graphql_latest(net: &dyn Net, items: &[(String, String, bool)], token: &str) -> Result<Vec<Option<Release>>, GitHubError> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let names: Vec<(String, String)> = items.iter().map(|(o, r, _)| (o.clone(), r.clone())).collect();
    let body = serde_json::json!({ "query": graphql_query(&names) }).to_string();
    let v = net.api_post("/graphql", token, &body)?;
    let data = match v.get("data") {
        Some(d) if d.is_object() => d,
        _ => {
            let why = v.get("errors").and_then(|e| e.get(0)).and_then(|e| e.get("message")).and_then(|m| m.as_str()).unwrap_or("no data");
            if why.to_lowercase().contains("rate limit") {
                return Err(GitHubError::RateLimit(format!("GitHub GraphQL rate limit reached ({}).", why)));
            }
            return Err(GitHubError::Other(format!("GitHub GraphQL: {}.", why)));
        }
    };
    Ok(items
        .iter()
        .enumerate()
        .map(|(i, (owner, repo, pre))| data.get(format!("r{}", i)).filter(|n| !n.is_null()).and_then(|n| graphql_pick(n, owner, repo, *pre)))
        .collect())
}

// ---------------------------------------------------------------------------
// The engine
// ---------------------------------------------------------------------------
/// How a check ended.
#[derive(Debug, Default)]
pub struct CheckRun {
    /// (key, result) for every project checked, in the order they finished.
    pub results: Vec<(String, CheckResult)>,
    /// The rate-limit message, if the check stopped there.
    pub limit: Option<String>,
    /// The Stop button was pressed.
    pub stopped: bool,
    /// Keys of the projects not checked (stopped or rate-limited), in list order.
    pub unchecked: Vec<String>,
    /// How many projects GraphQL answered (in how many requests).
    pub batched: usize,
    pub batches: usize,
}

/// Check `items`: GitHub ones through GraphQL first when there is a token, the rest with `workers`
/// requests at a time. `on_done(key, result)` is called (from any thread) as each one finishes;
/// `cancel` is looked at between requests.
pub fn run_check(net: &(dyn Net + Sync), items: &[CheckItem], token: &str, workers: usize, cancel: &AtomicBool, on_done: &(dyn Fn(&str, &CheckResult) + Sync)) -> CheckRun {
    let mut run = CheckRun::default();
    let mut done = vec![false; items.len()];
    // 1. GraphQL batches
    if !token.trim().is_empty() {
        let github: Vec<usize> = (0..items.len()).filter(|&i| items[i].is_github()).collect();
        for chunk in github.chunks(GRAPHQL_BATCH) {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            let ask: Vec<(String, String, bool)> = chunk.iter().map(|&i| (items[i].owner.clone(), items[i].repo.clone(), items[i].include_pre)).collect();
            match graphql_latest(net, &ask, token) {
                Ok(answers) => {
                    run.batches += 1;
                    for (&i, a) in chunk.iter().zip(answers) {
                        if let Some(r) = a {
                            let res: CheckResult = Ok(Some(r));
                            on_done(&items[i].key, &res);
                            run.results.push((items[i].key.clone(), res));
                            run.batched += 1;
                            done[i] = true;
                        }
                    }
                }
                // GraphQL unavailable (token without access, limit of its own, outage): REST does the rest
                Err(_) => break,
            }
        }
    }
    // 2. everything else, several at a time
    let rest: Vec<usize> = (0..items.len()).filter(|&i| !done[i]).collect();
    let next = AtomicUsize::new(0);
    let limited = AtomicBool::new(false);
    let limit: Mutex<Option<String>> = Mutex::new(None);
    let results: Mutex<Vec<(usize, CheckResult)>> = Mutex::new(Vec::new());
    let workers = workers.clamp(1, 16).min(rest.len().max(1));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                if cancel.load(Ordering::SeqCst) || limited.load(Ordering::SeqCst) {
                    break;
                }
                let n = next.fetch_add(1, Ordering::SeqCst);
                let Some(&i) = rest.get(n) else { break };
                let it = &items[i];
                match fetch_latest_for(net, &it.host, it.kind.as_deref(), &it.owner, &it.repo, token, it.include_pre) {
                    Err(GitHubError::RateLimit(m)) => {
                        // a limit for the whole run, not an error of this project
                        limited.store(true, Ordering::SeqCst);
                        limit.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(m);
                        break;
                    }
                    res => {
                        on_done(&it.key, &res);
                        results.lock().unwrap_or_else(|e| e.into_inner()).push((i, res));
                    }
                }
            });
        }
    });
    for (i, res) in results.into_inner().unwrap_or_else(|e| e.into_inner()) {
        done[i] = true;
        run.results.push((items[i].key.clone(), res));
    }
    run.limit = limit.into_inner().unwrap_or_else(|e| e.into_inner());
    run.stopped = run.limit.is_none() && cancel.load(Ordering::SeqCst);
    run.unchecked = (0..items.len()).filter(|&i| !done[i]).map(|i| items[i].key.clone()).collect();
    run
}

// ---------------------------------------------------------------------------
// Picking up a check that hit the rate limit
// ---------------------------------------------------------------------------
/// Seconds since 1970 now.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// When to try again after the limit: its reset time (or in an hour if unknown), plus half a minute.
pub fn resume_time(reset_at: Option<i64>, now: i64) -> i64 {
    match reset_at {
        Some(t) if t > now && t < now + 2 * 3600 => t + 30,
        _ => now + 3600,
    }
}

/// Remember `unchecked` (keys) to be checked at `at` (Unix seconds); keys already waiting are kept.
pub fn plan_resume(s: &mut Settings, unchecked: &[String], at: i64) {
    for k in unchecked {
        if !s.resume_keys.contains(k) {
            s.resume_keys.push(k.clone());
        }
    }
    s.resume_keys.truncate(MAX_PROJECTS);
    s.resume_at = if s.resume_keys.is_empty() { 0 } else { at };
}

/// These projects were checked: they no longer wait for a resume.
pub fn resume_done(s: &mut Settings, checked: &[String]) {
    if s.resume_keys.is_empty() {
        return;
    }
    s.resume_keys.retain(|k| !checked.contains(k));
    if s.resume_keys.is_empty() {
        s.resume_at = 0;
    }
}

/// When the waiting projects are due: Some(keys still in the list) and the wait is cleared; None if
/// nothing waits or it is not time yet.
pub fn take_resume(s: &mut Settings, projects: &[Project], now: i64) -> Option<Vec<String>> {
    if s.resume_keys.is_empty() || now < s.resume_at {
        return None;
    }
    let keys: Vec<String> = s.resume_keys.drain(..).filter(|k| projects.iter().any(|p| project_key(p) == *k)).collect();
    s.resume_at = 0;
    if keys.is_empty() { None } else { Some(keys) }
}

/// "14:05"-style text is formatted by the apps; this is the core wording around it.
pub fn resume_message(limit: &str, waiting: usize, when: &str) -> String {
    let base = limit.trim_end_matches('.').to_string();
    if when.is_empty() {
        format!("{}. {} not checked yet; they will be checked when the limit resets.", base, plural(waiting, "project"))
    } else {
        format!("{}. {} not checked yet; they will be checked automatically at {}.", base, plural(waiting, "project"), when)
    }
}

// ---------------------------------------------------------------------------
// Time ("YYYY-MM-DDTHH:MM:SS", local, as projects.json stores it)
// ---------------------------------------------------------------------------
/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Seconds of a "YYYY-MM-DDTHH:MM[:SS]" time on its own clock (only differences are meaningful).
pub fn iso_seconds(iso: &str) -> Option<i64> {
    let b = iso.as_bytes();
    if b.len() < 16 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') || b[13] != b':' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| iso.get(r).and_then(|s| s.parse::<i64>().ok());
    let (y, mo, d, h, mi) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?);
    let sec = if b.len() >= 19 && b[16] == b':' { n(17..19)? } else { 0 };
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || sec > 60 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + sec)
}

/// Is a scheduled check due? `last` is the last full check ("" = never), `every_hours` the interval
/// (0 = off).
pub fn auto_check_due(last: &str, now: &str, every_hours: u32) -> bool {
    if every_hours == 0 {
        return false;
    }
    match (iso_seconds(last), iso_seconds(now)) {
        (Some(a), Some(b)) => b - a >= every_hours as i64 * 3600 || b < a,
        _ => true,
    }
}

/// Daily check times (the server's "Check daily at"): "7:00, 19:30" -> ["07:00", "19:30"], sorted,
/// without repeats. Separators: commas, semicolons or spaces. Err(message) names the first bad one.
pub fn parse_check_times(text: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for part in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|p| !p.is_empty()) {
        let bad = || format!("\"{}\" is not a time. Use 24-hour times such as 07:00 or 19:30.", part);
        let (h, m) = part.split_once(':').ok_or_else(bad)?;
        let (h, m): (u32, u32) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
        if h > 23 || m > 59 || part.len() > 5 {
            return Err(bad());
        }
        out.push(format!("{:02}:{:02}", h, m));
    }
    out.sort();
    out.dedup();
    if out.len() > 24 {
        return Err("At most 24 daily check times.".into());
    }
    Ok(out)
}

/// Is a daily check due? True when one of `times` ("HH:MM", local) has passed today and neither the
/// last full check (`last_sync`) nor the last scheduled attempt (`last_try`, "" = none) was at or
/// after it. A server started after 07:00 that missed it catches up the same day, once.
pub fn daily_check_due(times: &[String], last_sync: &str, last_try: &str, now: &str) -> bool {
    let Some(now_s) = iso_seconds(now) else { return false };
    let today = now.get(0..10).unwrap_or("");
    let since = iso_seconds(last_sync).unwrap_or(i64::MIN).max(iso_seconds(last_try).unwrap_or(i64::MIN));
    times.iter().any(|t| match iso_seconds(&format!("{}T{}:00", today, t)) {
        Some(slot) => now_s >= slot && since < slot,
        None => false,
    })
}

/// Choices for "Check for updates every ..." (hours; 0 = off).
pub const CHECK_INTERVALS: [u32; 6] = [0, 1, 3, 6, 12, 24];

pub fn interval_text(hours: u32) -> String {
    match hours {
        0 => "Off".into(),
        1 => "Every hour".into(),
        24 => "Once a day".into(),
        h => format!("Every {} hours", h),
    }
}
