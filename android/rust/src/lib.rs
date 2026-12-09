//! JNI bridge for the Android app: the Java side calls `Core.call(op, argsJson)` and gets JSON back.
//!
//! All the logic stays in reporoost-core. This file only keeps the loaded projects.json in memory,
//! turns projects into rows for the list, and does the network through Java (`Http.request`), so
//! Android's own HTTPS stack, certificates and proxy settings are used.
//!
//! Network calls never hold the state lock, so the list stays usable while a check runs.

use jni::objects::{JClass, JObjectArray, JString, JValue};
use jni::sys::jstring;
use jni::JNIEnv;
use reporoost_core::*;
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

const HTTP_CLASS: &str = "io/github/aregar/reporoost/Http";

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------
struct State {
    path: PathBuf,
    data: Data,
    /// The file needs a newer version (see `can_save`), or could not be read: never write it.
    read_only: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// ETags and answers of the release lookups (reporoost-core cache.rs), shared by every call and
/// thread; loaded with the list, saved when a check finishes.
static CACHE: RwLock<Option<Arc<HttpCache>>> = RwLock::new(None);

fn cache() -> Arc<HttpCache> {
    if let Some(c) = CACHE.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return c.clone();
    }
    let mut w = CACHE.write().unwrap_or_else(|e| e.into_inner());
    w.get_or_insert_with(|| Arc::new(HttpCache::new())).clone()
}

fn cache_file(list: &std::path::Path) -> PathBuf {
    list.with_file_name("http-cache.json")
}

fn lock() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, path)
}

/// Save; Err(message) if it failed. A read-only file is silently left alone.
fn save(st: &State) -> Result<(), String> {
    if st.read_only {
        return Ok(());
    }
    write_atomic(&st.path, &data_to_json(&st.data)).map_err(|e| format!("Could not save projects.json: {}", e))
}

fn saved(st: &State, ok_msg: String) -> Value {
    match save(st) {
        Ok(()) => json!({ "ok": true, "message": ok_msg }),
        Err(e) => json!({ "ok": false, "message": e }),
    }
}

// ---------------------------------------------------------------------------
// Network through Java
// ---------------------------------------------------------------------------
struct Resp {
    status: u32,
    remaining: Option<i64>,
    /// Local "HH:MM" when the rate limit resets (formatted by Java), or "".
    reset: String,
    body: String,
}

struct JavaNet<'a, 'e> {
    env: RefCell<&'a mut JNIEnv<'e>>,
    rate: Cell<i64>, // -1 = unknown
    /// When the API limit resets (Unix seconds); 0 = unknown.
    reset_at: Cell<i64>,
    cache: Arc<HttpCache>,
}

impl<'a, 'e> JavaNet<'a, 'e> {
    fn new(env: &'a mut JNIEnv<'e>) -> Self {
        JavaNet { env: RefCell::new(env), rate: Cell::new(-1), reset_at: Cell::new(0), cache: cache() }
    }

    /// A GET through the ETag cache (If-None-Match; a 304 gives back the remembered body as a 200).
    fn get(&self, url: &str, headers: &str) -> Result<Resp, GitHubError> {
        let mut h = headers.to_string();
        if let Some(tag) = self.cache.etag(url) {
            h.push_str(&format!("If-None-Match: {}\n", tag));
        }
        let (mut r, etag) = self.request_full("GET", url, &h, "")?;
        let (status, body) = self.cache.finish(url, r.status, etag.as_deref(), std::mem::take(&mut r.body));
        r.status = status;
        r.body = body;
        Ok(r)
    }

    /// `Http.request(method, url, headers, body)` returns {status, rateRemaining, rateReset, body,
    /// etag, rateResetEpoch}; status -1 means the server could not be reached, and body is then the
    /// reason. Gives the response and its ETag header.
    fn request_full(&self, method: &str, url: &str, headers: &str, body: &str) -> Result<(Resp, Option<String>), GitHubError> {
        let mut guard = self.env.borrow_mut();
        let env: &mut JNIEnv = &mut guard;
        let r: jni::errors::Result<Vec<String>> = env.with_local_frame(16, |env| {
            let m = env.new_string(method)?;
            let u = env.new_string(url)?;
            let h = env.new_string(headers)?;
            let b = env.new_string(body)?;
            let res = env
                .call_static_method(
                    HTTP_CLASS,
                    "request",
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)[Ljava/lang/String;",
                    &[JValue::Object(&m), JValue::Object(&u), JValue::Object(&h), JValue::Object(&b)],
                )?
                .l()?;
            let arr = JObjectArray::from(res);
            let n = env.get_array_length(&arr)?;
            let mut out = Vec::with_capacity(n as usize);
            for i in 0..n {
                let s = JString::from(env.get_object_array_element(&arr, i)?);
                out.push(if s.is_null() { String::new() } else { env.get_string(&s)?.into() });
            }
            Ok(out)
        });
        let parts = match r {
            Ok(p) if p.len() >= 4 => p,
            Ok(_) => return Err(GitHubError::Network("Network error: request failed.".into())),
            Err(e) => {
                let _ = env.exception_clear();
                return Err(GitHubError::Network(format!("Network error: {}.", e)));
            }
        };
        let status: i64 = parts[0].trim().parse().unwrap_or(-1);
        if status < 0 {
            return Err(GitHubError::Network(parts[3].clone()));
        }
        if let Some(t) = parts.get(5).and_then(|t| t.trim().parse::<i64>().ok()) {
            self.reset_at.set(t);
        }
        let etag = parts.get(4).filter(|e| !e.is_empty()).cloned();
        Ok((Resp { status: status as u32, remaining: parts[1].trim().parse().ok(), reset: parts[2].clone(), body: parts[3].clone() }, etag))
    }
}

impl Net for JavaNet<'_, '_> {
    fn api_get(&self, path: &str, token: &str) -> Result<Value, GitHubError> {
        let mut headers = String::from("Accept: application/vnd.github+json\nX-GitHub-Api-Version: 2022-11-28\n");
        if !token.is_empty() {
            headers.push_str(&format!("Authorization: Bearer {}\n", token));
        }
        let r = self.get(&format!("https://api.github.com{}", path), &headers)?;
        if let Some(n) = r.remaining {
            self.rate.set(n);
        }
        match r.status {
            200..=299 => serde_json::from_str(&r.body).map_err(|_| GitHubError::Other("Unexpected response from GitHub.".into())),
            403 | 429 if r.remaining == Some(0) => {
                self.rate.set(0);
                let when = if r.reset.is_empty() { String::new() } else { format!(" Resets at {}.", r.reset) };
                Err(GitHubError::RateLimit(format!("GitHub API rate limit reached.{} Add a token in Settings for a higher limit.", when)))
            }
            404 => Err(GitHubError::not_found()),
            401 => Err(GitHubError::Other("GitHub rejected the token (401). Check it in Settings.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("GitHub returned HTTP {}.", s))),
        }
    }

    fn feed_get(&self, owner: &str, repo: &str) -> Result<String, GitHubError> {
        let url = format!("https://github.com/{}/{}/releases.atom", owner, repo);
        let r = self.get(&url, "Accept: application/atom+xml, application/xml;q=0.9, */*;q=0.8\n")?;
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
        let r = self.get(url, "Accept: application/json\n")?;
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
        let v = self.rate.get();
        if v < 0 { None } else { Some(v) }
    }

    fn rate_reset(&self) -> Option<i64> {
        let v = self.reset_at.get();
        if v <= 0 { None } else { Some(v) }
    }

    fn api_post(&self, path: &str, token: &str, body: &str) -> Result<Value, GitHubError> {
        if token.is_empty() {
            return Err(GitHubError::Other("GraphQL needs a token.".into()));
        }
        let headers = format!("Accept: application/json\nContent-Type: application/json\nAuthorization: Bearer {}\n", token);
        let (r, _) = self.request_full("POST", &format!("https://api.github.com{}", path), &headers, body)?;
        if let Some(n) = r.remaining {
            self.rate.set(n);
        }
        match r.status {
            200..=299 => serde_json::from_str(&r.body).map_err(|_| GitHubError::Other("Unexpected response from GitHub.".into())),
            403 | 429 if r.remaining == Some(0) => Err(GitHubError::RateLimit("GitHub GraphQL rate limit reached.".into())),
            401 => Err(GitHubError::Other("GitHub rejected the token (401). Check it in Settings.".into())),
            s if s >= 500 => Err(GitHubError::server_down(s)),
            s => Err(GitHubError::Other(format!("GitHub returned HTTP {}.", s))),
        }
    }
}

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------
fn s<'v>(args: &'v Value, k: &str) -> &'v str {
    args.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn b(args: &Value, k: &str) -> bool {
    args.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn err(msg: impl Into<String>) -> Value {
    json!({ "ok": false, "message": msg.into() })
}

fn not_open() -> Value {
    err("The project list is not loaded.")
}

fn row(p: &Project, colors: &std::collections::BTreeMap<String, usize>) -> Value {
    json!({
        "tabName": tab_name_of(p),
        "key": project_key(p),
        "name": star_name(p),
        "title": display_name(p),
        "customName": p.custom_name.clone().unwrap_or_default(),
        "repo": repo_label(p),
        "source": source_label(p),
        "release": release_label(p),
        "published": published_label(p),
        "checked": checked_label(p),
        "status": status_text(p),
        "kind": status_kind(p),
        "update": has_update(p),
        "favorite": p.favorite,
        "description": p.description,
        "tags": p.tags.iter().map(|t| json!([t, tag_slot(t, colors)])).collect::<Vec<_>>(),
        "releaseUrl": release_page(p),
        "repoUrl": repo_page(p),
        "tab": p.tab.clone().unwrap_or_default(),
        // the badge: the new release's tag, and the one seen before it (when known and different)
        "latestTag": p.latest.as_ref().map(|l| if l.tag.is_empty() { l.name.clone() } else { l.tag.clone() }).unwrap_or_default(),
        "seenTag": match (&p.seen_tag, &p.latest) {
            (Some(s), Some(l)) if has_update(p) && !s.is_empty() && *s != l.tag => s.clone(),
            _ => String::new(),
        },
    })
}

fn open(args: &Value) -> Value {
    let path = PathBuf::from(s(args, "path"));
    let mut g = lock();
    if let Some(st) = g.as_ref() {
        if st.path == path {
            return json!({ "ok": true, "readOnly": st.read_only, "message": "" });
        }
    }
    let mut message = String::new();
    let (mut data, read_only) = match std::fs::read_to_string(&path) {
        Ok(text) => match parse_data(&text) {
            Some(d) => {
                let ro = !can_save(&d.file_min_version, DATA_FORMAT_VERSION);
                if ro {
                    message = format!(
                        "Your project list was saved by a newer version of {} (file format {}; this version reads up to {}). To keep it safe, no changes will be saved. Please update the app.",
                        APP_NAME, d.file_min_version, DATA_FORMAT_VERSION
                    );
                }
                (d, ro)
            }
            None => {
                let aside = path.with_extension("json.unreadable");
                let _ = std::fs::copy(&path, &aside);
                message = "The saved project list could not be read. A copy was kept (projects.json.unreadable) and a new list was started.".into();
                (Data::default(), false)
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Data::default(), false),
        Err(e) => {
            message = format!("Could not read the saved project list ({}). Changes will not be saved until the app is restarted.", e);
            (Data::default(), true)
        }
    };
    // The token lives in Android's private app preferences (set by `setToken`), never in the file.
    data.settings.token.clear();
    let loaded = std::fs::read_to_string(cache_file(&path)).map(|t| HttpCache::from_json(&t)).unwrap_or_default();
    *CACHE.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(loaded));
    *g = Some(State { path, data, read_only });
    json!({ "ok": true, "readOnly": read_only, "message": message })
}

/// The list as shown: the current tab's projects that match the search and the filter, plus the
/// tab strip (Main first) with counts.
fn view(args: &Value) -> Value {
    let g = lock();
    let st = match g.as_ref() {
        Some(st) => st,
        None => return not_open(),
    };
    let d = &st.data;
    let tab = d.settings.tab.as_str();
    let order = sort_order(&d.projects, &d.settings.sort_col, d.settings.sort_asc);
    let (query, filter) = (s(args, "query"), s(args, "filter"));
    // "New releases": every project with an update, from every tab
    let all_new = args.get("allNew").and_then(|v| v.as_bool()).unwrap_or(false);
    // "All projects": every tab, as a filter (the tab shown and where new projects go stay)
    let all_tabs = args.get("allTabs").and_then(|v| v.as_bool()).unwrap_or(false) && !all_new;
    let filter = if all_new { "update" } else { filter };
    let matches = filter_matches_with(&d.projects, query, filter, false, &d.settings.dup_ignored);
    // "Search all tabs": a search or filter looks in every tab
    let wide = all_new || all_tabs || (d.settings.search_all_tabs && (!query.trim().is_empty() || !(filter.is_empty() || filter == "all")));
    let rows: Vec<Value> = order
        .into_iter()
        .filter(|&i| matches[i] && listed_in(&d.projects[i], tab, wide, true))
        .map(|i| {
            let mut r = row(&d.projects[i], &d.settings.tag_colors);
            r["otherTab"] = json!(!in_tab(&d.projects[i], tab));
            r
        })
        .collect();
    let tags: Vec<Value> = all_tags_with_updates(&d.projects).into_iter().map(|(t, n, u)| json!([t, n, u])).collect();
    let stats = tab_stats(&d.projects, &d.settings.tabs);
    let mut tabs = vec![json!({ "name": "", "label": MAIN_TAB, "color": -1, "rgb": MAIN_TAB_COLOR, "count": stats[0].0, "updates": stats[0].1 })];
    for (t, (n, u)) in d.settings.tabs.iter().zip(stats.iter().skip(1)) {
        tabs.push(json!({ "name": t.name, "label": t.name, "color": t.color, "rgb": tab_rgb(t.color), "count": n, "updates": u, "rule": t.tags.join(", ") }));
    }
    let i = if tab.is_empty() { 0 } else { find_tab(&d.settings.tabs, tab).map_or(0, |i| i + 1) };
    json!({
        "ok": true,
        "rows": rows,
        // in the current tab (All projects: in every tab)
        "total": if all_tabs { d.projects.len() } else { stats[i].0 },
        "updates": if all_tabs { d.projects.iter().filter(|p| has_update(p)).count() } else { stats[i].1 },
        "allTabs": all_tabs,
        "allTotal": d.projects.len(),
        "tab": tab,
        "tabs": tabs,
        "tags": tags,
        "lastSync": last_sync_label(&d.settings.last_sync),
        "readOnly": st.read_only,
        "wide": wide,
        "waiting": d.settings.resume_keys.len(),
        "allUpdates": d.projects.iter().filter(|p| has_update(p)).count(),
        "hasToken": !d.settings.token.trim().is_empty(),
    })
}

fn add(env: &mut JNIEnv, args: &Value) -> Value {
    let pref = match parse_project_ref(s(args, "text")) {
        Some(x) => x,
        None => {
            return err("Enter a project URL such as https://github.com/owner/repo, https://codeberg.org/owner/repo or https://gitlab.com/group/project (any GitLab, Gitea or Forgejo server works), or just owner/repo for GitHub.")
        }
    };
    let (owner, repo) = split_path(&pref.segs);
    let shown = if pref.host.is_empty() { format!("{}/{}", owner, repo) } else { format!("{}/{}/{}", host_label(&pref.host), owner, repo) };
    let token = {
        let g = lock();
        let st = match g.as_ref() {
            Some(st) => st,
            None => return not_open(),
        };
        if st.data.projects.iter().any(|p| project_key(p) == shown.to_lowercase()) {
            return err(format!("{} is already in the list.", shown));
        }
        if st.data.projects.len() >= MAX_PROJECTS {
            return err(format!("The list is full ({} projects).", MAX_PROJECTS));
        }
        st.data.settings.token.trim().to_string()
    };
    let net = JavaNet::new(env);
    let result: Result<(RepoInfo, Option<Release>), String> = if !pref.host.is_empty() {
        resolve_project(&net, &pref.host, pref.kind.as_deref(), &pref.segs, true).map(|(i, l)| (i, Some(l))).map_err(|e| e.to_string())
    } else {
        (|| {
            let latest = get_latest(&net, &owner, &repo, &token, true).map_err(|e| e.to_string());
            let info = match fetch_repo_info(&net, &owner, &repo, &token) {
                Ok(i) => i,
                Err(GitHubError::NotFound(m)) => return Err(m),
                // API unavailable (e.g. rate-limited): the release feed is enough.
                Err(_) => RepoInfo { owner: owner.clone(), repo: repo.clone(), title: repo.clone(), description: String::new(), html_url: format!("https://github.com/{}/{}", owner, repo), host: None, kind: None, topics: Vec::new() },
            };
            Ok((info, latest?))
        })()
    };
    let (info, latest) = match result {
        Ok(x) => x,
        Err(e) => return err(e),
    };
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let mut p = Project {
        owner: info.owner,
        repo: info.repo,
        host: info.host,
        kind: info.kind,
        title: info.title,
        description: info.description,
        html_url: info.html_url,
        include_prereleases: true, // "whatever is newest", as on the Releases page
        fmt: Some(2),
        // Baseline: the release that exists now counts as already seen.
        seen_id: latest.as_ref().map(|l| l.id.clone()),
        seen_tag: latest.as_ref().map(|l| l.tag.clone()),
        latest,
        last_checked: s(args, "now").to_string(),
        error: None,
        custom_name: None,
        starred: false,
        favorite: false,
        tags: if st.data.settings.topics_as_tags { clean_tags(info.topics.iter().map(|t| t.as_str())) } else { Vec::new() },
        topics: info.topics.clone(),
        // added while a tab is shown: it goes into that tab; from All projects or New releases
        // (`toMain`) into Main, where its tab rule may move it on
        tab: Some(st.data.settings.tab.clone()).filter(|t| !t.is_empty() && !args.get("toMain").and_then(|v| v.as_bool()).unwrap_or(false)),
        extra: Default::default(),
    };
    if let Some(n) = normalize_project(&serde_json::to_value(&p).unwrap_or_default()) {
        p = n;
    }
    if st.data.projects.iter().any(|x| project_key(x) == project_key(&p)) {
        return err("Already in the list.");
    }
    let ruled = rule_tags_for(&p, &st.data.settings.tag_rules);
    apply_rules(&mut p, &st.data.settings.tag_rules);
    let mut msg = match &p.latest {
        Some(l) => format!("Added {} - current release {}.", p.title, if l.tag.is_empty() { &l.name } else { &l.tag }),
        None => format!("Added {} - it has no published releases yet.", p.title),
    };
    if !ruled.is_empty() {
        msg.push_str(&format!(" Tagged by your rules: {}.", ruled.join(", ")));
    }
    if p.tab.is_none() {
        if let Some(t) = tab_for_tags(&st.data.settings.tabs, &p) {
            msg.push_str(&format!(" Moved to the tab {} by its tab rule.", t));
            p.tab = Some(t);
        }
    }
    st.data.projects.push(p);
    saved(st, msg)
}

/// Keys of the projects in tab `tab` ("" = Main), or of every project with `all`, updates first
/// then A-Z (the order a check goes through them).
fn check_keys(args: &Value) -> Value {
    let g = lock();
    match g.as_ref() {
        Some(st) => {
            let (tab, all) = (s(args, "tab"), b(args, "all"));
            let order = sort_order(&st.data.projects, "", true);
            let keys: Vec<String> = order.into_iter().map(|i| &st.data.projects[i]).filter(|p| all || in_tab(p, tab)).map(project_key).collect();
            json!({ "ok": true, "keys": keys })
        }
        None => not_open(),
    }
}

/// Drag to rearrange: put project `key` just before `target` (or just after it with `after`). The
/// first drag switches the sort to "manual", starting from the order on screen.
fn reorder(args: &Value) -> Value {
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let s_ = &mut st.data.settings;
    let mut msg = String::new();
    if s_.sort_col != "manual" {
        adopt_order(&mut st.data.projects, &s_.sort_col, s_.sort_asc);
        s_.sort_col = "manual".into();
        s_.sort_asc = true;
        msg = "Now sorted by your own order (Sort by changes it back).".into();
    }
    if !move_project(&mut st.data.projects, s(args, "key"), s(args, "target"), b(args, "after")) && msg.is_empty() {
        return json!({ "ok": true, "message": "" });
    }
    saved(st, msg)
}

/// Tab operations: select, add, rename, delete, colour, move left/right, move projects into one.
fn tab_op(op: &str, args: &Value) -> Value {
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let d = &mut st.data;
    let name = s(args, "name");
    let msg = match op {
        "selectTab" => {
            d.settings.tab = if name.is_empty() { String::new() } else { find_tab(&d.settings.tabs, name).map(|i| d.settings.tabs[i].name.clone()).unwrap_or_default() };
            String::new()
        }
        "addTab" => match add_tab(&mut d.settings.tabs, name) {
            Ok(n) => {
                let msg = format!("Tab {} added.", n);
                let r = saved(st, msg);
                return json!({ "ok": r["ok"], "message": r["message"], "name": n });
            }
            Err(e) => return err(e),
        },
        "renameTab" => match rename_tab(&mut d.settings.tabs, &mut d.projects, name, s(args, "new")) {
            Ok(n) => {
                if d.settings.tab.eq_ignore_ascii_case(name) {
                    d.settings.tab = n.clone();
                }
                format!("Tab renamed to {}.", n)
            }
            Err(e) => return err(e),
        },
        "deleteTab" => {
            let n = delete_tab(&mut d.settings.tabs, &mut d.projects, name);
            if d.settings.tab.eq_ignore_ascii_case(name) {
                d.settings.tab.clear();
            }
            format!("Tab {} deleted; its {} went back to {}.", name, plural(n, "project"), MAIN_TAB)
        }
        "tabColor" => {
            set_tab_color(&mut d.settings.tabs, name, args.get("color").and_then(|v| v.as_u64()).unwrap_or(0) as usize);
            String::new()
        }
        "shiftTab" => {
            shift_tab(&mut d.settings.tabs, name, args.get("delta").and_then(|v| v.as_i64()).unwrap_or(0) as isize);
            String::new()
        }
        "moveToTab" => {
            let keys: Vec<String> = s(args, "keys").lines().filter(|k| !k.is_empty()).map(String::from).collect();
            let n = move_to_tab(&mut d.projects, &d.settings.tabs, &keys, name);
            format!("Moved {} to {}.", plural(n, "project"), if name.is_empty() { MAIN_TAB } else { name })
        }
        "setTabTags" => match set_tab_tags(&mut d.settings.tabs, name, s(args, "text")) {
            Ok(tags) if tags.is_empty() => format!("The tab {} has no rule now.", name),
            Ok(tags) => {
                let n = apply_tab_rules(&mut d.projects, &d.settings.tabs, None);
                format!("Tab rule saved: projects tagged {} move into {}. {} moved from Main now.", tags.join(", "), name, plural(n, "project"))
            }
            Err(e) => return err(e),
        },
        _ => return err(format!("Unknown operation: {}", op)),
    };
    saved(st, msg)
}

/// Check one project. The result is kept in memory; `finishCheck` saves.
fn check_one(env: &mut JNIEnv, args: &Value) -> Value {
    let key = s(args, "key");
    let (p, token) = {
        let g = lock();
        let st = match g.as_ref() {
            Some(st) => st,
            None => return not_open(),
        };
        match st.data.projects.iter().find(|p| project_key(p) == key) {
            Some(p) => (p.clone(), st.data.settings.token.trim().to_string()),
            None => return err("No longer in the list."),
        }
    };
    let net = JavaNet::new(env);
    let host = p.host.clone().unwrap_or_default();
    let (latest, error) = match fetch_latest_for(&net, &host, p.kind.as_deref(), &p.owner, &p.repo, &token, p.include_prereleases) {
        Ok(r) => (r, None),
        // a limit for the whole run, not an error of this project
        Err(GitHubError::RateLimit(m)) => return json!({ "ok": false, "rateLimit": m, "message": m, "resetAt": net.rate_reset().unwrap_or(0) }),
        Err(e) => (None, Some(e.to_string())),
    };
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let q = match st.data.projects.iter_mut().find(|p| project_key(p) == key) {
        Some(q) => q,
        None => return err("No longer in the list."),
    };
    let r = record(q, latest, error, s(args, "now"));
    resume_done(&mut st.data.settings, &[key.to_string()]);
    r
}

/// Apply a check result to `q`; the answer for Java.
fn record(q: &mut Project, latest: Option<Release>, error: Option<String>, now: &str) -> Value {
    let before = q.latest.as_ref().map(|l| l.id.clone());
    apply_result(q, latest, error, now);
    let after = q.latest.as_ref().map(|l| l.id.clone());
    json!({
        "ok": true,
        "key": project_key(q),
        "update": has_update(q),
        // a release this check found for the first time (for notifications)
        "newRelease": has_update(q) && after != before,
        "error": q.error.is_some(),
        "name": display_name(q),
        "release": release_label(q),
    })
}

/// Check up to GRAPHQL_BATCH GitHub projects (keys separated by newlines) in one GraphQL request.
/// Needs a token; answers `results` for the ones GraphQL could answer and `rest`, the keys to check
/// one by one (everything without a token, other hosts, and what GraphQL left out).
fn check_batch(env: &mut JNIEnv, args: &Value) -> Value {
    let keys: Vec<String> = s(args, "keys").lines().filter(|k| !k.is_empty()).map(String::from).collect();
    let (items, token): (Vec<CheckItem>, String) = {
        let g = lock();
        let st = match g.as_ref() {
            Some(st) => st,
            None => return not_open(),
        };
        let items = keys.iter().filter_map(|k| st.data.projects.iter().find(|p| project_key(p) == *k)).map(CheckItem::from_project).collect();
        (items, st.data.settings.token.trim().to_string())
    };
    let github: Vec<&CheckItem> = items.iter().filter(|i| i.is_github()).take(GRAPHQL_BATCH).collect();
    if token.is_empty() {
        return json!({ "ok": true, "results": [], "rest": keys, "graphql": false });
    }
    if github.is_empty() {
        return json!({ "ok": true, "results": [], "rest": keys });
    }
    let net = JavaNet::new(env);
    let ask: Vec<(String, String, bool)> = github.iter().map(|i| (i.owner.clone(), i.repo.clone(), i.include_pre)).collect();
    let answers = match graphql_latest(&net, &ask, &token) {
        Ok(a) => a,
        // GraphQL unavailable: everything goes the usual way
        Err(_) => return json!({ "ok": true, "results": [], "rest": keys, "graphql": false }),
    };
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let now = s(args, "now").to_string();
    let mut results = Vec::new();
    let mut done: Vec<String> = Vec::new();
    for (item, answer) in github.iter().zip(answers) {
        if let Some(rel) = answer {
            if let Some(q) = st.data.projects.iter_mut().find(|p| project_key(p) == item.key) {
                results.push(record(q, Some(rel), None, &now));
                done.push(item.key.clone());
            }
        }
    }
    resume_done(&mut st.data.settings, &done);
    let rest: Vec<String> = keys.into_iter().filter(|k| !done.contains(k)).collect();
    json!({ "ok": true, "results": results, "rest": rest })
}

/// The release notes of a project's current release.
fn notes(env: &mut JNIEnv, args: &Value) -> Value {
    let (p, token) = {
        let g = lock();
        let st = match g.as_ref() {
            Some(st) => st,
            None => return not_open(),
        };
        match st.data.projects.iter().find(|p| project_key(p) == s(args, "key")) {
            Some(p) => (p.clone(), st.data.settings.token.trim().to_string()),
            None => return err("No longer in the list."),
        }
    };
    let net = JavaNet::new(env);
    match fetch_release_notes(&net, &p, &token) {
        Ok(n) => json!({ "ok": true, "name": display_name(&p), "title": n.title, "tag": n.tag, "url": n.url, "text": n.display() }),
        Err(e) => err(format!("Could not read the release notes: {}", e)),
    }
}

/// The projects a rate limit left unchecked, when they are due (and the wait is cleared).
fn take_resume_op() -> Value {
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let d = &mut st.data;
    match take_resume(&mut d.settings, &d.projects, unix_now()) {
        Some(keys) => {
            let r = saved(st, String::new());
            json!({ "ok": r["ok"], "keys": keys })
        }
        None => json!({ "ok": true, "keys": [], "resumeAt": d.settings.resume_at }),
    }
}

fn finish_check(args: &Value) -> Value {
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    if b(args, "full") {
        st.data.settings.last_sync = s(args, "now").to_string();
    }
    // a check stopped by the rate limit: the rest is checked when it resets
    let unchecked: Vec<String> = s(args, "unchecked").lines().filter(|k| !k.is_empty()).map(String::from).collect();
    if !unchecked.is_empty() {
        let reset = args.get("resetAt").and_then(|v| v.as_i64()).filter(|&t| t > 0);
        plan_resume(&mut st.data.settings, &unchecked, resume_time(reset, unix_now()));
    }
    if let Some(c) = CACHE.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if let Some(text) = c.take_json_if_changed() {
            let _ = write_atomic(&cache_file(&st.path), &text);
        }
    }
    let r = saved(st, String::new());
    json!({ "ok": r["ok"], "message": r["message"], "resumeAt": st.data.settings.resume_at, "waiting": st.data.settings.resume_keys.len() })
}

/// Run `f` on the project with this key and save.
fn with_project(args: &Value, f: impl FnOnce(&mut Project, &mut Settings) -> String) -> Value {
    let key = s(args, "key").to_string();
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let settings = &mut st.data.settings;
    let p = match st.data.projects.iter_mut().find(|p| project_key(p) == key) {
        Some(p) => p,
        None => return err("No longer in the list."),
    };
    let msg = f(p, settings);
    saved(st, msg)
}

/// Mark these projects (keys separated by newlines; none = every project) as seen.
fn mark_seen(args: &Value) -> Value {
    let keys: Vec<&str> = s(args, "keys").lines().filter(|k| !k.is_empty()).collect();
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let mut n = 0;
    for p in st.data.projects.iter_mut() {
        if (keys.is_empty() || keys.contains(&project_key(p).as_str())) && has_update(p) {
            if let Some(l) = p.latest.clone() {
                p.seen_id = Some(l.id);
                p.seen_tag = Some(l.tag);
                n += 1;
            }
        }
    }
    let msg = if n > 0 { format!("Marked {} as seen.", plural(n, "project")) } else { "No updates to mark.".to_string() };
    saved(st, msg)
}

fn remove(args: &Value) -> Value {
    let key = s(args, "key");
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let before = st.data.projects.len();
    let mut name = String::new();
    st.data.projects.retain(|p| {
        if project_key(p) == key {
            name = display_name(p);
            false
        } else {
            true
        }
    });
    if st.data.projects.len() == before {
        return err("No longer in the list.");
    }
    saved(st, format!("Removed {}.", name))
}

/// Import a file. mode "preview": only say what it holds (nothing changes); "merge": add new
/// projects, tags, colours and rules to mine; "replace": use the file's list instead of mine.
fn import_text(args: &Value) -> Value {
    let text = s(args, "text");
    let raw: Value = match serde_json::from_str(text.trim_start_matches('\u{feff}')) {
        Ok(v) => v,
        Err(e) => return err(format!("Could not read that file as JSON: {}", e)),
    };
    let (projects, skipped) = match parse_import(&raw) {
        None => return err("This file has no project list."),
        Some((p, _)) if p.is_empty() => return err("No valid projects found in this file."),
        Some(x) => x,
    };
    let mode = s(args, "mode");
    if mode == "preview" {
        return json!({ "ok": true, "projects": projects.len(), "skipped": skipped, "rules": parse_import_rules(&raw).len(), "tabs": parse_import_tabs(&raw).len() });
    }
    if mode != "merge" && mode != "replace" {
        return err(format!("Unknown import mode: {}", mode));
    }
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let replace = mode == "replace";
    let report = apply_import(&mut st.data, &raw, projects, replace);
    let skip_note = if skipped > 0 { format!(" {} invalid or duplicate entries skipped.", skipped) } else { String::new() };
    let msg = import_message(&report, replace) + &skip_note;
    saved(st, msg + " Check for updates to refresh them.")
}

fn export_text(args: &Value) -> Value {
    let g = lock();
    let st = match g.as_ref() {
        Some(st) => st,
        None => return not_open(),
    };
    if st.data.projects.is_empty() {
        return err("There are no projects to export yet.");
    }
    let payload = build_export(&st.data.projects, &st.data.settings, s(args, "now"));
    json!({ "ok": true, "text": serde_json::to_string_pretty(&payload).unwrap_or_default(), "count": st.data.projects.len() })
}

fn get_settings() -> Value {
    let g = lock();
    match g.as_ref() {
        Some(st) => {
            let s = &st.data.settings;
            json!({
                "ok": true,
                "checkOnLaunch": s.check_on_launch,
                "topicsAsTags": s.topics_as_tags,
                "updateColor": update_color_index(&s.update_color),
                "updateColorNames": UPDATE_COLOR_NAMES,
                "sortCol": s.sort_col,
                "sortAsc": s.sort_asc,
                "rules": rules_to_text(&s.tag_rules),
                "searchAllTabs": s.search_all_tabs,
            })
        }
        None => not_open(),
    }
}

fn set_settings(args: &Value) -> Value {
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let s = &mut st.data.settings;
    if let Some(v) = args.get("checkOnLaunch").and_then(|v| v.as_bool()) {
        s.check_on_launch = v;
    }
    if let Some(v) = args.get("topicsAsTags").and_then(|v| v.as_bool()) {
        s.topics_as_tags = v;
    }
    if let Some(v) = args.get("searchAllTabs").and_then(|v| v.as_bool()) {
        s.search_all_tabs = v;
    }
    if let Some(i) = args.get("updateColor").and_then(|v| v.as_u64()) {
        s.update_color = clean_update_color(UPDATE_COLOR_NAMES.get(i as usize).copied().unwrap_or("")).to_string();
    }
    if let Some(c) = args.get("sortCol").and_then(|v| v.as_str()) {
        s.sort_col = if SORTABLE.contains(&c) { c.to_string() } else { String::new() };
        s.sort_asc = args.get("sortAsc").and_then(|v| v.as_bool()).unwrap_or(true);
    }
    saved(st, String::new())
}

fn dispatch(env: &mut JNIEnv, op: &str, args: &Value) -> Value {
    match op {
        "open" => open(args),
        "setToken" => {
            if let Some(st) = lock().as_mut() {
                st.data.settings.token = s(args, "token").trim().to_string();
            }
            json!({ "ok": true })
        }
        "view" => view(args),
        "add" => add(env, args),
        "checkKeys" => check_keys(args),
        "reorder" => reorder(args),
        "selectTab" | "addTab" | "renameTab" | "deleteTab" | "tabColor" | "shiftTab" | "moveToTab" | "setTabTags" => tab_op(op, args),
        "checkOne" => check_one(env, args),
        "checkBatch" => check_batch(env, args),
        "takeResume" => take_resume_op(),
        "notes" => notes(env, args),
        "finishCheck" => finish_check(args),
        "markSeen" => mark_seen(args),
        "remove" => remove(args),
        "favorite" => with_project(args, |p, _| {
            p.favorite = !p.favorite;
            if p.favorite { format!("{} added to favorites.", display_name(p)) } else { format!("{} removed from favorites.", display_name(p)) }
        }),
        "setTags" => with_project(args, |p, settings| {
            let typed = parse_tags(s(args, "text"));
            let shown = p.tags.clone();
            if !apply_tag_edit(p, &shown, &typed) {
                return String::new();
            }
            let mut msg = format!("Tags of {} saved.", display_name(p));
            if p.tab.is_none() {
                if let Some(t) = tab_for_tags(&settings.tabs, p) {
                    msg.push_str(&format!(" Moved to the tab {} by its tab rule.", t));
                    p.tab = Some(t);
                }
            }
            msg
        }),
        "rename" => with_project(args, |p, _| apply_rename(p, s(args, "text")).unwrap_or_default()),
        "import" => import_text(args),
        "export" => export_text(args),
        "getSettings" => get_settings(),
        "setSettings" => set_settings(args),
        // the Android app's own version (android/rust/Cargo.toml), not the Windows app's
        "about" => json!({ "ok": true, "name": APP_NAME, "version": env!("CARGO_PKG_VERSION"), "url": REPO_URL, "tagColorNames": TAG_COLOR_NAMES, "tabColors": TAB_COLORS }),
        _ => err(format!("Unknown operation: {}", op)),
    }
}

/// `static native String call(String op, String argsJson)` of io.github.aregar.reporoost.Core.
#[no_mangle]
pub extern "system" fn Java_io_github_aregar_reporoost_Core_call<'l>(mut env: JNIEnv<'l>, _class: JClass<'l>, op: JString<'l>, args: JString<'l>) -> jstring {
    let mut text = |s: &JString| -> String {
        if s.is_null() {
            String::new()
        } else {
            env.get_string(s).map(|j| j.into()).unwrap_or_default()
        }
    };
    let op = text(&op);
    let args = text(&args);
    let args: Value = serde_json::from_str(&args).unwrap_or(Value::Null);
    let out = dispatch(&mut env, &op, &args).to_string();
    env.new_string(out).map(|j| j.into_raw()).unwrap_or(std::ptr::null_mut())
}
