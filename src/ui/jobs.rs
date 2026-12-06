//! Background work: update checks, star sync, starring, and what happens when each one finishes.

use super::*;

impl App {
    /// The Check for updates button: the projects of the current tab. With no tabs of your own
    /// (everything is in Main) that is every project, which counts as a full check.
    pub(super) fn check_updates(&self) {
        let tab = self.current_tab();
        if tab.is_empty() && self.data.borrow().settings.tabs.is_empty() {
            self.check_projects(None);
            return;
        }
        let keys = tab_keys(&self.data.borrow().projects, &tab);
        if keys.is_empty() {
            let name = if tab.is_empty() { MAIN_TAB } else { tab.as_str() };
            self.set_status(&format!("The tab {} has no projects yet.", name));
            return;
        }
        self.check_projects(Some(keys));
    }

    /// Check every project, or only those whose key is in `only` (selected rows, newly synced stars).
    pub(super) fn check_projects(&self, only: Option<Vec<String>>) {
        if self.busy.get() {
            return;
        }
        let only_selected = only.is_some();
        // in list order as shown, so the "Checking..." rows clear from the top down
        let snapshot: Vec<Project> = {
            let data = self.data.borrow();
            let view = self.view.borrow();
            let wanted = |p: &Project| only.as_ref().map_or(true, |k| k.contains(&project_key(p)));
            let mut seen = vec![false; data.projects.len()];
            let mut out: Vec<Project> = Vec::new();
            // the listed ones first, then any that the filter hides
            for i in view.iter().copied().chain(0..data.projects.len()) {
                if i < data.projects.len() && !seen[i] {
                    seen[i] = true;
                    if wanted(&data.projects[i]) {
                        out.push(data.projects[i].clone());
                    }
                }
            }
            out
        };
        if snapshot.is_empty() {
            self.set_status(if only_selected { "Select one or more projects first." } else { "Nothing to check - add a project first." });
            return;
        }
        let full = only.is_none();
        let token = self.token();
        let total = snapshot.len();
        *self.checking.borrow_mut() = snapshot.iter().map(project_key).collect();
        self.set_busy(true, Some(&CheckProgress { done: 0, total, updates: 0, errors: 0 }.text("")));
        self.set_progress(Prog::Part(0, total));
        unsafe {
            InvalidateRect(self.ctl.get().list, null(), 0);
        }
        let cancel = self.new_cancel();
        let net = self.net.clone();
        let target = self.hwnd.get() as usize;
        std::thread::spawn(move || {
            let now = now_iso();
            let items: Vec<CheckItem> = snapshot.iter().map(CheckItem::from_project).collect();
            let by_key: std::collections::HashMap<String, &Project> = snapshot.iter().map(|p| (project_key(p), p)).collect();
            let (done, updates, errors) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
            // called from the worker threads as each project finishes
            let on_done = |key: &str, res: &CheckResult| {
                match res {
                    Ok(r) => {
                        if let Some(p) = by_key.get(key) {
                            let mut q = (*p).clone();
                            apply_result(&mut q, r.clone(), None, &now);
                            if has_update(&q) {
                                updates.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                    }
                    Err(_) => {
                        errors.fetch_add(1, Ordering::SeqCst);
                    }
                }
                let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                let progress = CheckProgress { done: d.min(total), total, updates: updates.load(Ordering::SeqCst), errors: errors.load(Ordering::SeqCst) };
                let current = by_key.get(key).map(|p| repo_path(p)).unwrap_or_default();
                post_job(target, Job::Progress { progress, current, finished: Some(key.to_string()) });
            };
            net.cache.take_hits();
            let run = run_check(&*net, &items, &token, CHECK_WORKERS, &cancel, &on_done);
            let results = run.results.into_iter().map(|(k, r)| match r {
                Ok(x) => (k, x, None),
                Err(e) => (k, None, Some(e.to_string())),
            }).collect();
            let full = full && run.limit.is_none() && !run.stopped;
            post_job(target, Job::Checked {
                results, rate: net.rate_remaining(), reset: net.rate_reset(), limit: run.limit, unchecked: run.unchecked, full, stopped: run.stopped,
                batched: run.batched, batches: run.batches, cached: net.cache.take_hits(),
            });
        });
    }

    /// Right-click > Release notes: read the notes of the current release (in the background) and
    /// show them.
    pub(super) fn show_release_notes(&self) {
        let Some(p) = self.first_selected() else {
            self.set_status("Select a project first.");
            return;
        };
        if p.latest.is_none() {
            self.set_status("This project has no release yet.");
            return;
        }
        self.set_status(&format!("Reading the release notes of {} ...", display_name(&p)));
        let (net, token, target) = (self.net.clone(), self.token(), self.hwnd.get() as usize);
        std::thread::spawn(move || {
            let result = fetch_release_notes(&*net, &p, &token).map_err(|e| e.to_string());
            post_job(target, Job::Notes { name: display_name(&p), result });
        });
    }

    pub(super) fn sync_stars(&self) {
        if self.busy.get() {
            return;
        }
        let (user, token) = {
            let d = self.data.borrow();
            (d.settings.github_user.clone(), d.settings.token.trim().to_string())
        };
        if user.is_empty() && token.is_empty() {
            message_box(
                self.hwnd.get(),
                "To sync starred repositories, enter your GitHub username in Settings
(or a personal access token, which syncs the token owner's stars).",
                MB_OK | MB_ICONINFORMATION,
            );
            dialogs::show_settings(self);
            return;
        }
        let who = if user.is_empty() { "your account".to_string() } else { user.clone() };
        self.set_busy(true, Some(&star_progress_text(&who, 1, 0)));
        self.set_progress(Prog::Busy);
        let cancel = self.new_cancel();
        let net = self.net.clone();
        let target = self.hwnd.get() as usize;
        std::thread::spawn(move || {
            let mut on_page = |page: usize, so_far: usize| {
                if cancel.load(Ordering::SeqCst) {
                    return false;
                }
                if page > 1 {
                    post_job(target, Job::StarPage { who: who.clone(), page, so_far });
                }
                true
            };
            let result = fetch_starred_with(&*net, &user, &token, &mut on_page).map_err(|e| e.to_string());
            let stopped = result.is_err() && cancel.load(Ordering::SeqCst);
            post_job(target, Job::Stars { who, result, stopped });
        });
    }

    /// Two-way star sync: star (`star`) or unstar these GitHub repositories (key, owner, repo) on the
    /// token owner's account, in the background with progress and Stop. Returns false (and says
    /// why) if it could not start.
    pub fn run_star_job(&self, targets: Vec<(String, String, String)>, star: bool) -> bool {
        if targets.is_empty() {
            return false;
        }
        if self.busy.get() {
            self.set_status("Wait for the current check or sync to finish.");
            return false;
        }
        let token = self.token();
        let total = targets.len();
        let verb = if star { "Starring" } else { "Unstarring" };
        self.set_busy(true, Some(&format!("{} {} on GitHub ...", verb, plural(total, "project"))));
        self.set_progress(Prog::Part(0, total));
        let cancel = self.new_cancel();
        let net = self.net.clone();
        let target = self.hwnd.get() as usize;
        std::thread::spawn(move || {
            let (mut ok, mut failed, mut stopped) = (Vec::new(), Vec::new(), false);
            for (i, (key, owner, repo)) in targets.iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    stopped = true;
                    break;
                }
                post_job(target, Job::Working { done: i, total, text: format!("{} {} of {} on GitHub \u{b7} {}/{}", verb, i + 1, total, owner, repo) });
                match set_star(&*net, owner, repo, &token, star) {
                    Ok(()) => ok.push(key.clone()),
                    Err(e) => {
                        let fatal = matches!(&e, GitHubError::Other(m) if m.contains("token") || m.contains("Starring"));
                        failed.push((format!("{}/{}", owner, repo), e.to_string()));
                        if fatal {
                            // a token problem fails every one the same way: say it once
                            for (_, o, r) in targets.iter().skip(i + 1) {
                                failed.push((format!("{}/{}", o, r), String::new()));
                            }
                            break;
                        }
                    }
                }
            }
            post_job(target, Job::Starred { star, ok, failed, stopped });
        });
        true
    }

    pub(super) fn apply_star_sync(&self, who: &str, starred: Vec<RepoInfo>) {
        let hwnd = self.hwnd.get();
        let mut plan = plan_star_sync(&self.data.borrow().projects, &starred);
        refresh_topics(&mut self.data.borrow_mut().projects, &starred); // saved by the caller
        if self.data.borrow().settings.topics_as_tags {
            for p in plan.new.iter_mut() {
                p.tags = clean_tags(p.topics.iter().map(|t| t.as_str()));
            }
        }
        {
            let rules = &self.data.borrow().settings.tag_rules;
            for p in plan.new.iter_mut() {
                apply_rules(p, rules);
            }
        }
        let total = starred.len();
        let mut added_keys: Vec<String> = Vec::new();
        let mut removed = 0;
        if !plan.new.is_empty() {
            let mut text = format!(
                "{} has {} starred repositories: {} already in your list, {} new.",
                who, total, plan.present, plan.new.len() + plan.over_cap
            );
            if plan.over_cap > 0 {
                text.push_str(&format!("

The list is limited to {} projects, so only {} can be added.", MAX_PROJECTS, plan.new.len()));
            }
            text.push_str(&format!("

Add {} project(s) to the list?", plan.new.len()));
            if message_box(hwnd, &text, MB_YESNO | MB_ICONQUESTION) == IDYES {
                added_keys = plan.new.iter().map(project_key).collect();
                let mut d = self.data.borrow_mut();
                let d = &mut *d;
                merge_projects(&mut d.projects, plan.new);
                apply_tab_rules(&mut d.projects, &d.settings.tabs, Some(&added_keys));
            }
        }
        if !plan.unstarred.is_empty() {
            let names = {
                let d = self.data.borrow();
                let list: Vec<String> = d.projects.iter().filter(|p| plan.unstarred.contains(&project_key(p))).map(|p| format!("{}/{}", p.owner, p.repo)).collect();
                list.iter().take(8).cloned().collect::<Vec<_>>().join("
") + if list.len() > 8 { "
..." } else { "" }
            };
            let text = format!(
                "{} project(s) added by an earlier star sync are no longer starred:

{}

Remove them from the list? (Projects you added yourself are never removed.)",
                plan.unstarred.len(), names
            );
            if message_box(hwnd, &text, MB_YESNO | MB_ICONQUESTION) == IDYES {
                self.data.borrow_mut().projects.retain(|p| !plan.unstarred.contains(&project_key(p)));
                self.forget_view();
                removed = plan.unstarred.len();
            }
        }
        if added_keys.is_empty() && removed == 0 {
            let full = if plan.over_cap > 0 { format!(" (the list is full: {} projects at most)", MAX_PROJECTS) } else { String::new() };
            self.set_status(&format!("Star sync: {} starred repositories, nothing changed{}.", total, full));
            return;
        }
        self.persist();
        self.render();
        let mut msg = format!("Star sync: {} added", added_keys.len());
        if removed > 0 {
            msg.push_str(&format!(", {} removed", removed));
        }
        self.set_status(&(msg + "."));
        if !added_keys.is_empty() && !self.startup_chain.get() {
            // fetch the current release of the new ones right away (it becomes their "seen" baseline)
            self.check_projects(Some(added_keys));
        }
    }

    pub(super) fn on_job(&self, job: Job) {
        match job {
            Job::Progress { progress, current, finished } => {
                if !self.busy.get() {
                    return; // late message from a finished run
                }
                if let Some(k) = finished {
                    self.checking.borrow_mut().remove(&k);
                    unsafe {
                        InvalidateRect(self.ctl.get().list, null(), 0);
                    }
                }
                if !self.cancel.borrow().as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                    self.set_status(&progress.text(&current)); // keep "Stopping ..." once Stop was pressed
                }
                self.set_progress(Prog::Part(progress.done, progress.total));
                return;
            }
            Job::Working { done, total, text } => {
                if self.busy.get() {
                    if !self.cancel.borrow().as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                        self.set_status(&text);
                    }
                    self.set_progress(Prog::Part(done, total));
                }
                return;
            }
            Job::StarPage { who, page, so_far } => {
                if self.busy.get() && !self.cancel.borrow().as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                    self.set_status(&star_progress_text(&who, page, so_far));
                }
                return;
            }
            Job::Notes { name, result } => {
                // not a busy job: a check may be running meanwhile
                match result {
                    Ok(notes) => {
                        self.set_status(&format!("Release notes of {}: {}.", name, if notes.tag.is_empty() { &notes.title } else { &notes.tag }));
                        dialogs::show_notes(self, &name, &notes);
                    }
                    Err(e) => self.set_status(&format!("Could not read the release notes of {}: {}", name, e)),
                }
                return;
            }
            Job::PanelNotes { key, id, result } => {
                self.panel_notes_done(key, id, result);
                return;
            }
            job => self.on_result(job),
        }
    }

    pub(super) fn on_result(&self, job: Job) {
        let chained = matches!(job, Job::Stars { .. }) && self.startup_chain.get();
        self.handle_job(job);
        if chained {
            // launch refresh: the star sync is done (whatever its outcome); now check every project
            self.startup_chain.set(false);
            self.startup_check();
        }
    }

    pub(super) fn handle_job(&self, job: Job) {
        self.set_busy(false, None);
        self.set_progress(Prog::Off);
        *self.cancel.borrow_mut() = None;
        if !self.checking.borrow().is_empty() {
            self.checking.borrow_mut().clear(); // stopped or rate-limited: the rest keep their old state
            unsafe {
                InvalidateRect(self.ctl.get().list, null(), 0);
            }
        }
        match job {
            Job::Progress { .. } | Job::StarPage { .. } | Job::Working { .. } => {}
            Job::Starred { star, ok, failed, stopped } => {
                if star && !ok.is_empty() {
                    // starred by us: from now on they count as synced stars (unstarring one on
                    // GitHub makes the next Sync stars offer to remove it)
                    for p in self.data.borrow_mut().projects.iter_mut() {
                        if ok.contains(&project_key(p)) {
                            p.starred = true;
                        }
                    }
                    self.persist();
                }
                let verb = if star { "Starred" } else { "Unstarred" };
                let mut msg = format!("{} {} on GitHub", verb, plural(ok.len(), "project"));
                if stopped {
                    msg.push_str(" (stopped)");
                }
                if !failed.is_empty() {
                    let names: Vec<String> = failed.iter().take(3).map(|(n, _)| n.clone()).collect();
                    let more = if failed.len() > 3 { format!(" and {} more", failed.len() - 3) } else { String::new() };
                    msg.push_str(&format!(". Could not {} {}{}: {}", if star { "star" } else { "unstar" }, names.join(", "), more, failed[0].1));
                }
                self.set_status(&(msg + "."));
            }
            Job::Stars { stopped: true, .. } => self.set_status("Star sync stopped. Nothing was changed."),
            Job::Stars { result: Err(e), .. } => {
                self.set_status("Could not read the starred repositories.");
                if !self.startup_chain.get() {
                    message_box(self.hwnd.get(), &e, MB_OK | MB_ICONERROR);
                }
            }
            Job::Stars { who, result: Ok(list), .. } => {
                self.apply_star_sync(&who, list);
                self.mark_synced();
                self.persist();
            }
            Job::Added(Err(e)) => {
                self.set_status("Could not add project.");
                message_box(self.hwnd.get(), &e, MB_OK | MB_ICONERROR);
            }
            Job::Added(Ok((info, latest))) => {
                let mut p = Project {
                    owner: info.owner, repo: info.repo, host: info.host, kind: info.kind, title: info.title, description: info.description, html_url: info.html_url,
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
                    tags: if self.data.borrow().settings.topics_as_tags { clean_tags(info.topics.iter().map(|t| t.as_str())) } else { Vec::new() },
                    topics: info.topics.clone(),
                    // added while a tab is shown: it goes into that tab
                    tab: Some(self.current_tab()).filter(|t| !t.is_empty()),
                    extra: Default::default(),
                };
                // keep the same cleaning as imports (long titles etc.)
                if let Some(n) = normalize_project(&serde_json::to_value(&p).unwrap_or_default()) {
                    p = n;
                }
                if self.data.borrow().projects.iter().any(|x| project_key(x) == project_key(&p)) {
                    self.set_status("Already in the list.");
                    return;
                }
                // auto-tag rules
                let ruled = {
                    let rules = &self.data.borrow().settings.tag_rules;
                    let new = rule_tags_for(&p, rules);
                    apply_rules(&mut p, rules);
                    new
                };
                let mut msg = match &p.latest {
                    Some(l) => format!("Added {} - current release {}.", p.title, if l.tag.is_empty() { &l.name } else { &l.tag }),
                    None => format!("Added {} - it has no published releases yet.", p.title),
                };
                if !ruled.is_empty() {
                    msg.push_str(&format!(" Tagged by your rules: {}.", ruled.join(", ")));
                }
                let star_it = self.data.borrow().settings.stars_two_way && p.host.as_deref().map_or(true, str::is_empty);
                let key = project_key(&p);
                if p.tab.is_none() {
                    if let Some(t) = tab_for_tags(&self.data.borrow().settings.tabs, &p) {
                        msg.push_str(&format!(" Moved to the tab {} by its tab rule.", t));
                        p.tab = Some(t);
                    }
                }
                self.data.borrow_mut().projects.push(p);
                self.persist();
                unsafe { SetWindowTextW(self.ctl.get().entry, w("").as_ptr()) };
                if self.filter_active() {
                    self.clear_filter(); // a filtered-out new project would look like it was not added
                } else {
                    self.render();
                }
                self.set_status(&msg);
                if star_it {
                    let targets = github_targets(&self.data.borrow().projects, &[key]);
                    self.run_star_job(targets, true);
                }
            }
            Job::Notes { .. } | Job::PanelNotes { .. } => {}
            Job::Checked { results, rate, reset, limit, unchecked, full, stopped, batched, batches, cached } => {
                let auto = self.auto_check.replace(false);
                if full {
                    self.mark_synced();
                }
                let now = now_iso();
                let mut errors = 0;
                // "Name v1.2" of releases this check found for the first time (for the notification)
                let mut fresh: Vec<String> = Vec::new();
                {
                    let mut data = self.data.borrow_mut();
                    for (key, latest, err) in &results {
                        if let Some(p) = data.projects.iter_mut().find(|p| project_key(p) == *key) {
                            if err.is_some() {
                                errors += 1;
                            }
                            let before = p.latest.as_ref().map(|l| l.id.clone());
                            apply_result(p, latest.clone(), err.clone(), &now);
                            if has_update(p) && p.latest.as_ref().map(|l| l.id.clone()) != before {
                                fresh.push(format!("{} {}", display_name(p), release_label(p)));
                            }
                        }
                    }
                    let checked: Vec<String> = results.iter().map(|r| r.0.clone()).collect();
                    resume_done(&mut data.settings, &checked);
                }
                // repositories renamed or moved on GitHub: follow them to the new address
                let moved = fix_renames(&mut self.data.borrow_mut().projects);
                if !moved.is_empty() {
                    self.forget_view();
                }
                if limit.is_some() {
                    // the projects not reached are checked when the limit resets
                    let at = resume_time(reset, unix_now());
                    plan_resume(&mut self.data.borrow_mut().settings, &unchecked, at);
                }
                self.persist();
                self.net.save_cache(&self.cache_path);
                self.render();
                if !fresh.is_empty() && (auto || !self.window_visible()) {
                    self.notify_releases(&fresh);
                }
                if let Some(m) = limit {
                    self.schedule_resume();
                    let (waiting, at) = {
                        let s = &self.data.borrow().settings;
                        (s.resume_keys.len(), s.resume_at)
                    };
                    self.set_status(&resume_message(&m, waiting, &local_hhmm(at)));
                    return;
                }
                // updates among the projects this check covered (one tab may be only part of the list)
                let checked_updates = || {
                    let d = self.data.borrow();
                    results.iter().filter(|(k, _, _)| d.projects.iter().any(|p| project_key(p) == *k && has_update(p))).count()
                };
                if stopped {
                    let updates = checked_updates();
                    let mut msg = format!("Stopped after {} of {} project(s); the rest were not checked. {} update(s) available", results.len(), results.len() + unchecked.len(), updates);
                    if errors > 0 {
                        msg.push_str(&format!(", {} error(s)", errors));
                    }
                    self.set_status(&(msg + "."));
                    return;
                }
                let updates = checked_updates();
                let mut msg = format!("Checked {} project(s): {} update(s) available", results.len(), updates);
                if errors > 0 {
                    msg.push_str(&format!(", {} error(s)", errors));
                }
                // how it was done: GraphQL batches, answers the servers said were unchanged
                let mut how = Vec::new();
                if batched > 0 {
                    how.push(format!("{} via GraphQL in {} request{}", batched, batches, if batches == 1 { "" } else { "s" }));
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
                // the whole list was checked: point out possible duplicates (a tab may not show them)
                let dups = if !full { 0 } else {
                    let d = self.data.borrow();
                    find_duplicates(&d.projects, &d.settings.dup_ignored).len()
                };
                if dups > 0 {
                    msg.push_str(&format!(". {} group{} of possible duplicates (Show > Possible duplicates)", dups, if dups == 1 { "" } else { "s" }));
                }
                self.set_status(&(msg + "."));
            }
        }
    }
}
