//! The list in memory and the operations the web UI calls (`POST /api/<op>` with JSON). Ported
//! from the Android bridge (android/rust/src/lib.rs): same operations and messages, with the
//! network done in Rust (net.rs) and the checks run by the server itself (checker.rs).
//!
//! Network calls never hold the state lock, so the list stays usable while a check runs.

use crate::net::UreqNet;
use crate::{now_iso, write_atomic};
use reporoost_core::*;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

pub struct State {
    pub path: PathBuf,
    pub data: Data,
    /// The file needs a newer version (see `can_save`), or could not be read: never write it.
    pub read_only: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// The GitHub token, read from its secret file at start; never sent to the browser or saved.
static TOKEN: RwLock<String> = RwLock::new(String::new());
/// ETags and answers of the release lookups, shared by every request and check.
static CACHE: RwLock<Option<Arc<HttpCache>>> = RwLock::new(None);
/// The last status message (what the status line shows).
static STATUS: Mutex<String> = Mutex::new(String::new());

pub fn lock() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn token() -> String {
    TOKEN.read().unwrap_or_else(|e| e.into_inner()).trim().to_string()
}

pub fn set_status(msg: &str) {
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = msg.to_string();
}

pub fn status() -> String {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn cache() -> Arc<HttpCache> {
    if let Some(c) = CACHE.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return c.clone();
    }
    let mut w = CACHE.write().unwrap_or_else(|e| e.into_inner());
    w.get_or_insert_with(|| Arc::new(HttpCache::new())).clone()
}

pub fn cache_file(list: &std::path::Path) -> PathBuf {
    list.with_file_name("reporoost-cache.json")
}

/// Write the ETag cache if it changed.
pub fn save_cache(st: &State) {
    if let Some(text) = cache().take_json_if_changed() {
        let _ = write_atomic(&cache_file(&st.path), &text);
    }
}

pub fn net() -> UreqNet {
    UreqNet::new(cache())
}

/// Save; Err(message) if it failed. A read-only file is silently left alone.
pub fn save(st: &State) -> Result<(), String> {
    if st.read_only {
        return Ok(());
    }
    write_atomic(&st.path, &data_to_json(&st.data)).map_err(|e| format!("Could not save projects.json: {}", e))
}

fn saved(st: &State, ok_msg: String) -> Value {
    let r = match save(st) {
        Ok(()) => json!({ "ok": true, "message": ok_msg }),
        Err(e) => json!({ "ok": false, "message": e }),
    };
    if let Some(m) = r["message"].as_str().filter(|m| !m.is_empty()) {
        set_status(m);
    }
    r
}

/// Load the list (and the cache) at start. Returns a message for the log, if any.
pub fn open(path: PathBuf, token: String) -> String {
    let mut message = String::new();
    let (mut data, read_only) = match std::fs::read_to_string(&path) {
        Ok(text) => match parse_data(&text) {
            Some(d) => {
                let ro = !can_save(&d.file_min_version, DATA_FORMAT_VERSION);
                if ro {
                    message = format!(
                        "The project list was saved by a newer version of {} (file format {}; this version reads up to {}). To keep it safe, no changes will be saved.",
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
            message = format!("Could not read the saved project list ({}). Changes will not be saved until the server is restarted.", e);
            (Data::default(), true)
        }
    };
    // The token comes from its secret file only. A copied Windows list carries the token encrypted
    // for that Windows account (DPAPI), which cannot be read here: drop it from the server's copy.
    data.settings.token = token.clone();
    data.settings.token_protected.clear();
    *TOKEN.write().unwrap_or_else(|e| e.into_inner()) = token;
    let loaded = std::fs::read_to_string(cache_file(&path)).map(|t| HttpCache::from_json(&t)).unwrap_or_default();
    *CACHE.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(loaded));
    *lock() = Some(State { path, data, read_only });
    if !message.is_empty() {
        set_status(&message);
    }
    message
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
fn s<'v>(args: &'v Value, k: &str) -> &'v str {
    args.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn b(args: &Value, k: &str) -> bool {
    args.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}

pub fn err(msg: impl Into<String>) -> Value {
    let m = msg.into();
    set_status(&m);
    json!({ "ok": false, "message": m })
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
        "hasRelease": p.latest.is_some(),
        "latestTag": p.latest.as_ref().map(|l| if l.tag.is_empty() { l.name.clone() } else { l.tag.clone() }).unwrap_or_default(),
        "seenTag": match (&p.seen_tag, &p.latest) {
            (Some(s), Some(l)) if has_update(p) && !s.is_empty() && *s != l.tag => s.clone(),
            _ => String::new(),
        },
    })
}

// ---------------------------------------------------------------------------
// Operations
// ---------------------------------------------------------------------------
/// The list as shown: the current tab's projects that match the search and the filter, plus the
/// tabs (Main first) with counts, and the tags. `allNew` = New releases (every tab); `allTabs` =
/// All projects (every tab, a filter only: the tab shown and where new projects go stay as they are).
fn view(args: &Value) -> Value {
    let g = lock();
    let st = match g.as_ref() {
        Some(st) => st,
        None => return not_open(),
    };
    let d = &st.data;
    let tab = d.settings.tab.as_str();
    let order = sort_order(&d.projects, &d.settings.sort_col, d.settings.sort_asc);
    let (query, filter, tags_only) = (s(args, "query"), s(args, "filter"), b(args, "tagsOnly"));
    let all_new = b(args, "allNew");
    let all_tabs = b(args, "allTabs") && !all_new;
    let filter = if all_new { "update" } else if filter.is_empty() { "all" } else { filter };
    let matches = filter_matches_with(&d.projects, query, filter, tags_only, &d.settings.dup_ignored);
    // a tag chip lists that tag from every tab; "Search all tabs" widens a search or filter
    let wide = all_new || all_tabs || tags_only || (d.settings.search_all_tabs && (!query.trim().is_empty() || !(filter.is_empty() || filter == "all")));
    let rows: Vec<Value> = order
        .into_iter()
        .filter(|&i| matches[i] && listed_in(&d.projects[i], tab, wide, true))
        .map(|i| {
            let mut r = row(&d.projects[i], &d.settings.tag_colors);
            r["otherTab"] = json!(!in_tab(&d.projects[i], tab));
            r
        })
        .collect();
    let tags: Vec<Value> = all_tags_with_updates(&d.projects).into_iter().map(|(t, n, u)| json!([t.clone(), n, u, tag_slot(&t, &d.settings.tag_colors)])).collect();
    let stats = tab_stats(&d.projects, &d.settings.tabs);
    let mut tabs = vec![json!({ "name": "", "label": MAIN_TAB, "color": -1, "rgb": MAIN_TAB_COLOR, "count": stats[0].0, "updates": stats[0].1 })];
    for (t, (n, u)) in d.settings.tabs.iter().zip(stats.iter().skip(1)) {
        tabs.push(json!({ "name": t.name, "label": t.name, "color": t.color, "rgb": tab_rgb(t.color), "count": n, "updates": u, "rule": t.tags.join(", ") }));
    }
    let i = if tab.is_empty() { 0 } else { find_tab(&d.settings.tabs, tab).map_or(0, |i| i + 1) };
    json!({
        "ok": true,
        "rows": rows,
        "total": if all_tabs { d.projects.len() } else { stats[i].0 },
        "updates": if all_tabs { d.projects.iter().filter(|p| has_update(p)).count() } else { stats[i].1 },
        "allTabs": all_tabs,
        "allTotal": d.projects.len(),
        "tab": tab,
        "tabs": tabs,
        "tags": tags,
        "untagged": d.projects.iter().filter(|p| p.tags.is_empty()).count(),
        "lastSync": last_sync_label(&d.settings.last_sync),
        "readOnly": st.read_only,
        "wide": wide,
        "waiting": d.settings.resume_keys.len(),
        "allUpdates": d.projects.iter().filter(|p| has_update(p)).count(),
        "hasToken": !token().is_empty(),
        "updateColor": update_color_index(&d.settings.update_color),
        "sortCol": d.settings.sort_col,
        "sortAsc": d.settings.sort_asc,
        "searchAllTabs": d.settings.search_all_tabs,
        "status": status(),
        "check": crate::checker::progress(),
    })
}

fn add(args: &Value) -> Value {
    let pref = match parse_project_ref(s(args, "text")) {
        Some(x) => x,
        None => {
            return err("Enter a project URL such as https://github.com/owner/repo, https://codeberg.org/owner/repo or https://gitlab.com/group/project (any GitLab, Gitea or Forgejo server works), or just owner/repo for GitHub.")
        }
    };
    let (owner, repo) = split_path(&pref.segs);
    let shown = if pref.host.is_empty() { format!("{}/{}", owner, repo) } else { format!("{}/{}/{}", host_label(&pref.host), owner, repo) };
    {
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
    }
    let token = token();
    let net = net();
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
        last_checked: now_iso(),
        error: None,
        custom_name: None,
        starred: false,
        favorite: false,
        tags: if st.data.settings.topics_as_tags { clean_tags(info.topics.iter().map(|t| t.as_str())) } else { Vec::new() },
        topics: info.topics.clone(),
        // added while a tab is shown: it goes into that tab; from All projects or New releases
        // (`toMain`) into Main, where its tab rule may move it on
        tab: Some(st.data.settings.tab.clone()).filter(|t| !t.is_empty() && !b(args, "toMain")),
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

/// Drag to rearrange (the Android app): put project `key` just before `target` (or just after it
/// with `after`). The first drag switches the sort to "manual", starting from the order on screen.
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

/// Tab operations: select, add, rename, delete, colour, move left/right, move projects into one,
/// tab rule.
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

/// The release notes of a project's current release.
fn notes(args: &Value) -> Value {
    let p = {
        let g = lock();
        let st = match g.as_ref() {
            Some(st) => st,
            None => return not_open(),
        };
        match st.data.projects.iter().find(|p| project_key(p) == s(args, "key")) {
            Some(p) => p.clone(),
            None => return err("No longer in the list."),
        }
    };
    if p.latest.is_none() {
        return err("This project has no release yet.");
    }
    match fetch_release_notes(&net(), &p, &token()) {
        Ok(n) => json!({ "ok": true, "name": display_name(&p), "title": n.title, "tag": n.tag, "url": n.url, "text": n.display() }),
        Err(e) => json!({ "ok": false, "message": format!("Could not read the release notes: {}", e) }),
    }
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
    if text.len() as u64 > MAX_IMPORT_BYTES {
        return err("That file is too large to be a RepoRoost export.");
    }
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

/// The export file (same format as the Android app; never the token).
pub fn export_text() -> Result<(String, usize), String> {
    let g = lock();
    let st = g.as_ref().ok_or("The project list is not loaded.")?;
    if st.data.projects.is_empty() {
        return Err("There are no projects to export yet.".into());
    }
    let payload = build_export(&st.data.projects, &st.data.settings, &now_iso());
    Ok((serde_json::to_string_pretty(&payload).unwrap_or_default(), st.data.projects.len()))
}

fn get_settings() -> Value {
    let g = lock();
    match g.as_ref() {
        Some(st) => {
            let s = &st.data.settings;
            json!({
                "ok": true,
                "checkOnLaunch": s.check_on_launch,
                "checkEvery": s.check_every,
                "checkAt": s.check_at.join(", "),
                "intervals": CHECK_INTERVALS.iter().map(|&h| json!([h, interval_text(h)])).collect::<Vec<_>>(),
                "topicsAsTags": s.topics_as_tags,
                "updateColor": update_color_index(&s.update_color),
                "updateColorNames": UPDATE_COLOR_NAMES,
                "sortCol": s.sort_col,
                "sortAsc": s.sort_asc,
                "rules": rules_to_text(&s.tag_rules),
                "searchAllTabs": s.search_all_tabs,
                "hasToken": !token().is_empty(),
                "readOnly": st.read_only,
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
    if let Some(v) = args.get("checkEvery").and_then(|v| v.as_u64()) {
        s.check_every = if CHECK_INTERVALS.contains(&(v as u32)) { v as u32 } else { 0 };
    }
    if let Some(v) = args.get("checkAt").and_then(|v| v.as_str()) {
        match parse_check_times(v) {
            Ok(t) => s.check_at = t,
            Err(e) => return err(e),
        }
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
    let quiet = b(args, "quiet");
    let r = saved(st, if quiet { String::new() } else { "Settings saved.".into() });
    r
}

/// Save the auto-tag rules typed in the Tag rules dialog ("Tags: words" per line); with `applyAll`
/// also tag every project they match now (otherwise they apply to projects added from now on).
fn set_rules(args: &Value) -> Value {
    let (rules, errors) = parse_rules_text(s(args, "text"));
    if !errors.is_empty() {
        let more = if errors.len() > 5 { format!(" ... and {} more", errors.len() - 5) } else { String::new() };
        return err(format!("Not saved: {}{} Write each rule as  Tags: words  for example  Port, Games: recomp*, native port", errors[..errors.len().min(5)].join(" "), more));
    }
    let mut g = lock();
    let st = match g.as_mut() {
        Some(st) => st,
        None => return not_open(),
    };
    let d = &mut st.data;
    d.settings.tag_rules = rules;
    let mut msg = format!("Saved {}.", plural(d.settings.tag_rules.len(), "auto-tag rule"));
    if b(args, "applyAll") {
        let plan = plan_rules(&d.projects, &d.settings.tag_rules);
        for (i, _) in &plan {
            apply_rules(&mut d.projects[*i], &d.settings.tag_rules);
        }
        let moved = apply_tab_rules(&mut d.projects, &d.settings.tabs, None);
        msg.push_str(&format!(" Tagged {} now.", plural(plan.len(), "project")));
        if moved > 0 {
            msg.push_str(&format!(" {} moved from Main by tab rules.", plural(moved, "project")));
        }
    }
    saved(st, msg)
}

pub fn dispatch(op: &str, args: &Value) -> Value {
    match op {
        "view" => view(args),
        "add" => add(args),
        "selectTab" | "addTab" | "renameTab" | "deleteTab" | "tabColor" | "shiftTab" | "moveToTab" | "setTabTags" => tab_op(op, args),
        "check" => crate::checker::start_from_ui(args),
        "stop" => crate::checker::stop(),
        "notes" => notes(args),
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
        "reorder" => reorder(args),
        "export" => match export_text() {
            Ok((text, count)) => json!({ "ok": true, "text": text, "count": count }),
            Err(e) => err(e),
        },
        "getSettings" => get_settings(),
        "setSettings" => set_settings(args),
        "setRules" => set_rules(args),
        "about" => json!({
            "ok": true, "name": APP_NAME, "version": env!("CARGO_PKG_VERSION"), "coreVersion": APP_VERSION, "url": REPO_URL,
            "tagColorNames": TAG_COLOR_NAMES, "tabColors": TAB_COLORS, "filters": STATUS_FILTERS, "noTags": NO_TAGS_TERM,
        }),
        _ => err(format!("Unknown operation: {}", op)),
    }
}
