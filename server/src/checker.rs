//! Checks run by the server: on request from the web UI, on a schedule ("Check for updates
//! every ..."), at start (Check on launch) and when a rate limit resets (the projects it left out).
//! One check at a time; progress is read by the web UI (`view` carries it).

use crate::ops::{self, set_status};
use crate::{local_hhmm, now_iso};
use reporoost_core::*;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Default)]
struct Progress {
    running: bool,
    done: usize,
    total: usize,
    updates: usize,
    errors: usize,
    current: String,
}

static PROGRESS: Mutex<Progress> = Mutex::new(Progress { running: false, done: 0, total: 0, updates: 0, errors: 0, current: String::new() });
static CANCEL: AtomicBool = AtomicBool::new(false);
/// When the scheduler last started a daily check ("Check daily at"), so one that ends without a
/// full check (rate limit, stopped) is not started again every 30 seconds.
static LAST_DAILY: Mutex<String> = Mutex::new(String::new());

fn prog() -> std::sync::MutexGuard<'static, Progress> {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner())
}

/// For the web UI: is a check running, and how far is it.
pub fn progress() -> Value {
    let p = prog();
    if !p.running {
        return json!({ "running": false });
    }
    let cp = CheckProgress { done: p.done, total: p.total, updates: p.updates, errors: p.errors };
    json!({ "running": true, "done": p.done, "total": p.total, "percent": cp.percent(), "text": cp.text(&p.current) })
}

pub fn is_running() -> bool {
    prog().running
}

pub enum Scope {
    /// Every project (a full check: sets the last check time).
    All,
    /// The projects in one tab ("" = Main).
    Tab(String),
    /// These keys (a resume after the rate limit).
    Keys(Vec<String>),
}

/// `check` from the web UI: {all: true} or {tab: name}; no arguments = the tab shown.
pub fn start_from_ui(args: &Value) -> Value {
    let all = args.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
    // the Android app's "Check now" on one project: keys separated by newlines
    let keys: Vec<String> = args.get("keys").and_then(|v| v.as_str()).unwrap_or("").lines().filter(|k| !k.is_empty()).map(String::from).collect();
    let scope = if !keys.is_empty() {
        Scope::Keys(keys)
    } else if all {
        Scope::All
    } else {
        let tab = match args.get("tab").and_then(|v| v.as_str()) {
            Some(t) => t.to_string(),
            None => ops::lock().as_ref().map(|st| st.data.settings.tab.clone()).unwrap_or_default(),
        };
        // with no tabs of your own, Main is everything: a full check
        let no_tabs = ops::lock().as_ref().map_or(true, |st| st.data.settings.tabs.is_empty());
        if tab.is_empty() && no_tabs { Scope::All } else { Scope::Tab(tab) }
    };
    match start(scope) {
        Ok(()) => json!({ "ok": true, "check": progress() }),
        Err(e) => ops::err(e),
    }
}

pub fn stop() -> Value {
    if is_running() {
        CANCEL.store(true, Ordering::SeqCst);
        set_status("Stopping after the requests in progress ...");
    }
    json!({ "ok": true })
}

/// Start a check in the background. Err if one is running or there is nothing to check.
pub fn start(scope: Scope) -> Result<(), String> {
    let (snapshot, full) = {
        let g = ops::lock();
        let st = g.as_ref().ok_or("The project list is not loaded.")?;
        let d = &st.data;
        let order = sort_order(&d.projects, "", true);
        let pick: Vec<Project> = order
            .into_iter()
            .map(|i| &d.projects[i])
            .filter(|p| match &scope {
                Scope::All => true,
                Scope::Tab(t) => in_tab(p, t),
                Scope::Keys(k) => k.contains(&project_key(p)),
            })
            .cloned()
            .collect();
        (pick, matches!(scope, Scope::All))
    };
    if snapshot.is_empty() {
        return Err("There is nothing to check here.".into());
    }
    {
        let mut p = prog();
        if p.running {
            return Err("A check is already running.".into());
        }
        *p = Progress { running: true, total: snapshot.len(), ..Default::default() };
    }
    CANCEL.store(false, Ordering::SeqCst);
    let total = snapshot.len();
    set_status(&CheckProgress { done: 0, total, updates: 0, errors: 0 }.text(""));
    std::thread::spawn(move || run(snapshot, full));
    Ok(())
}

fn run(snapshot: Vec<Project>, full: bool) {
    let token = ops::token();
    let net = ops::net();
    let now = now_iso();
    let items: Vec<CheckItem> = snapshot.iter().map(CheckItem::from_project).collect();
    let by_key: std::collections::HashMap<String, &Project> = snapshot.iter().map(|p| (project_key(p), p)).collect();
    let done = AtomicUsize::new(0);
    let on_done = |key: &str, res: &CheckResult| {
        let mut upd = false;
        let mut error = false;
        match res {
            Ok(r) => {
                if let Some(p) = by_key.get(key) {
                    let mut q = (*p).clone();
                    apply_result(&mut q, r.clone(), None, &now);
                    upd = has_update(&q);
                }
            }
            Err(_) => error = true,
        }
        let d = done.fetch_add(1, Ordering::SeqCst) + 1;
        let mut p = prog();
        p.done = d.min(p.total);
        p.updates += upd as usize;
        p.errors += error as usize;
        p.current = by_key.get(key).map(|p| repo_path(p)).unwrap_or_default();
    };
    net.cache.take_hits();
    let run = run_check(&net, &items, &token, CHECK_WORKERS, &CANCEL, &on_done);
    let cached = net.cache.take_hits();
    let full = full && run.limit.is_none() && !run.stopped;
    let msg = finish(run, full, net.rate_remaining(), net.rate_reset(), cached);
    set_status(&msg);
    println!("{}", msg);
    *prog() = Progress::default();
}

/// Apply the results to the list, save, and say how it went.
fn finish(run: CheckRun, full: bool, rate: Option<i64>, reset: Option<i64>, cached: usize) -> String {
    let now = now_iso();
    let mut g = ops::lock();
    let Some(st) = g.as_mut() else { return "The project list is not loaded.".into() };
    let mut errors = 0;
    let mut fresh: Vec<String> = Vec::new();
    for (key, res) in &run.results {
        let (latest, err) = match res {
            Ok(x) => (x.clone(), None),
            Err(e) => (None, Some(e.to_string())),
        };
        if let Some(p) = st.data.projects.iter_mut().find(|p| project_key(p) == *key) {
            if err.is_some() {
                errors += 1;
            }
            let before = p.latest.as_ref().map(|l| l.id.clone());
            apply_result(p, latest, err, &now);
            if has_update(p) && p.latest.as_ref().map(|l| l.id.clone()) != before {
                fresh.push(format!("{} {}", display_name(p), release_label(p)));
            }
        }
    }
    let checked: Vec<String> = run.results.iter().map(|r| r.0.clone()).collect();
    resume_done(&mut st.data.settings, &checked);
    // repositories renamed or moved on GitHub: follow them to the new address
    let moved = fix_renames(&mut st.data.projects);
    if full {
        st.data.settings.last_sync = now.clone();
    }
    if run.limit.is_some() {
        plan_resume(&mut st.data.settings, &run.unchecked, resume_time(reset, unix_now()));
    }
    let save_err = ops::save(st).err();
    ops::save_cache(st);
    if let Some(e) = save_err {
        return e;
    }
    if !fresh.is_empty() {
        println!("New releases: {}", fresh.join(", "));
    }
    if let Some(m) = run.limit {
        let s = &st.data.settings;
        return resume_message(&m, s.resume_keys.len(), &local_hhmm(s.resume_at));
    }
    let updates = run.results.iter().filter(|(k, _)| st.data.projects.iter().any(|p| project_key(p) == *k && has_update(p))).count();
    if run.stopped {
        let mut msg = format!("Stopped after {} of {} project(s); the rest were not checked. {} update(s) available", run.results.len(), run.results.len() + run.unchecked.len(), updates);
        if errors > 0 {
            msg.push_str(&format!(", {} error(s)", errors));
        }
        return msg + ".";
    }
    let mut msg = format!("Checked {} project(s): {} update(s) available", run.results.len(), updates);
    if errors > 0 {
        msg.push_str(&format!(", {} error(s)", errors));
    }
    let mut how = Vec::new();
    if run.batched > 0 {
        how.push(format!("{} via GraphQL in {} request{}", run.batched, run.batches, if run.batches == 1 { "" } else { "s" }));
    }
    if cached > 0 {
        how.push(format!("{} unchanged since the last check", cached));
    }
    if !how.is_empty() {
        msg.push_str(&format!(" ({})", how.join(", ")));
    }
    if let Some(r) = rate {
        msg.push_str(&format!(". API calls left this hour: {}", r));
    }
    if !moved.is_empty() {
        let list: Vec<String> = moved.iter().take(3).map(|(a, b)| format!("{} -> {}", a, b)).collect();
        let more = if moved.len() > 3 { format!(" and {} more", moved.len() - 3) } else { String::new() };
        msg.push_str(&format!(". Renamed on GitHub, updated: {}{}", list.join(", "), more));
    }
    msg + "."
}

/// The background scheduler: Check on launch, "Check for updates every ...", "Check daily at ...",
/// and the projects a rate limit left out once it resets. Looks every 30 seconds.
pub fn scheduler() {
    std::thread::sleep(Duration::from_secs(5));
    let on_launch = ops::lock().as_ref().is_some_and(|st| st.data.settings.check_on_launch);
    if on_launch {
        let _ = start(Scope::All);
    }
    loop {
        std::thread::sleep(Duration::from_secs(30));
        if is_running() {
            continue;
        }
        let due = {
            let mut g = ops::lock();
            let Some(st) = g.as_mut() else { continue };
            let d = &mut st.data;
            if let Some(keys) = take_resume(&mut d.settings, &d.projects, unix_now()) {
                let _ = ops::save(st);
                Some(Scope::Keys(keys))
            } else if auto_check_due(&d.settings.last_sync, &now_iso(), d.settings.check_every) {
                Some(Scope::All)
            } else if daily_check_due(&d.settings.check_at, &d.settings.last_sync, &LAST_DAILY.lock().unwrap_or_else(|e| e.into_inner()), &now_iso()) {
                *LAST_DAILY.lock().unwrap_or_else(|e| e.into_inner()) = now_iso();
                println!("Daily check ({})", d.settings.check_at.join(", "));
                Some(Scope::All)
            } else {
                None
            }
        };
        if let Some(scope) = due {
            if let Err(e) = start(scope) {
                // nothing to check (empty list): wait for the next interval instead of retrying
                if let Some(st) = ops::lock().as_mut() {
                    st.data.settings.last_sync = now_iso();
                }
                eprintln!("scheduled check skipped: {}", e);
            }
        }
    }
}
