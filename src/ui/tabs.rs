//! The tab strip between the filter row and the list: "Main" plus the user's own coloured tabs, and
//! a "+" pill that adds one. Painted by the main window (WM_ERASEBKGND) like the rounded search
//! boxes; clicks arrive as WM_LBUTTONDOWN / WM_CONTEXTMENU on the main window.
//!
//! Left click shows a tab; right click opens its menu (check, rename, colour, move, delete).
//! Projects are moved between tabs from the list's right-click menu (Move to tab).

use super::*;

/// Menu ids of the list's "Move to tab" submenu: MOVE_NONE = no tab, MOVE_BASE + i = tab i.
pub(super) const M_MOVE_NEW: u32 = 5999;
pub(super) const M_MOVE_NONE: u32 = 6000;
pub(super) const M_MOVE_BASE: u32 = 6001;

impl App {
    /// The tab shown ("" = Main).
    pub(super) fn current_tab(&self) -> String {
        self.data.borrow().settings.tab.clone()
    }

    /// Lay the pills out in `strip` (one row; squeezed with an ellipsis when they do not fit).
    pub(super) fn layout_tabs(&self, strip: RECT) {
        self.tab_strip.set(strip);
        let (names, stats): (Vec<String>, Vec<(usize, usize)>) = {
            let d = self.data.borrow();
            (std::iter::once(String::new()).chain(d.settings.tabs.iter().map(|t| t.name.clone())).collect(), tab_stats(&d.projects, &d.settings.tabs))
        };
        unsafe {
            let hdc = GetDC(self.hwnd.get());
            let old = SelectObject(hdc, self.fonts.get().bold as HGDIOBJ);
            let width = |text: &str| -> i32 {
                let t = w(text);
                let mut sz = SIZE { cx: 0, cy: 0 };
                GetTextExtentPoint32W(hdc, t.as_ptr(), (t.len() - 1) as i32, &mut sz);
                sz.cx + self.s(24)
            };
            let labels: Vec<String> = names.iter().zip(&stats).map(|(n, s)| tab_label(n, *s)).collect();
            let mut widths: Vec<i32> = labels.iter().map(|l| width(l)).collect();
            let plus_text = if names.len() == 1 { "+  New tab" } else { "+" };
            let plus_w = width(plus_text).max(self.s(34));
            SelectObject(hdc, old);
            ReleaseDC(self.hwnd.get(), hdc);
            let gap = self.s(6);
            let avail = (strip.right - strip.left) - plus_w - gap * widths.len() as i32;
            let need: i32 = widths.iter().sum();
            if need > avail && need > 0 {
                let min = self.s(56);
                for wd in widths.iter_mut() {
                    *wd = ((*wd as i64 * avail.max(0) as i64 / need as i64) as i32).max(min);
                }
            }
            let mut x = strip.left;
            let mut rects = Vec::with_capacity(names.len());
            for (name, wd) in names.into_iter().zip(widths) {
                rects.push((name, RECT { left: x, top: strip.top, right: x + wd, bottom: strip.bottom }));
                x += wd + gap;
            }
            *self.tab_rects.borrow_mut() = rects;
            *self.tab_labels.borrow_mut() = labels;
            self.plus_rect.set(RECT { left: x, top: strip.top, right: (x + plus_w).min(strip.right.max(x + plus_w)), bottom: strip.bottom });
            *self.plus_text.borrow_mut() = plus_text.to_string();
        }
    }

    /// Repaint the strip after a change (names, counts, the current tab).
    pub(super) fn refresh_tabs(&self) {
        let strip = self.tab_strip.get();
        if strip.right <= strip.left {
            return;
        }
        self.layout_tabs(strip);
        unsafe {
            let mut r = strip;
            r.top -= 2;
            r.bottom += 2;
            RedrawWindow(self.hwnd.get(), &r, null_mut(), RDW_INVALIDATE | RDW_ERASE);
        }
    }

    pub(super) unsafe fn draw_tabs(&self, hdc: HDC) {
        let p = self.pal();
        let current = self.current_tab();
        let colors: Vec<usize> = std::iter::once(usize::MAX).chain(self.data.borrow().settings.tabs.iter().map(|t| t.color)).collect();
        let rects = self.tab_rects.borrow();
        let labels = self.tab_labels.borrow();
        SetBkMode(hdc, TRANSPARENT as i32);
        let e = self.s(10);
        for (i, (name, r)) in rects.iter().enumerate() {
            let selected = name.eq_ignore_ascii_case(&current);
            // Every tab is filled with its colour (deep shades: white text reads on all of them, see
            // TAB_COLORS); the one shown gets a ring in the text colour and bold text.
            let fill = hex(if colors[i] == usize::MAX { MAIN_TAB_COLOR } else { tab_rgb(colors[i]) });
            let (line, text) = (if selected { p.fg } else { fill }, hex(0xFFFFFF));
            let br = CreateSolidBrush(fill);
            let pen = CreatePen(PS_SOLID, if selected { self.s(2) } else { 1 }, line);
            let (ob, op) = (SelectObject(hdc, br as HGDIOBJ), SelectObject(hdc, pen as HGDIOBJ));
            RoundRect(hdc, r.left, r.top, r.right, r.bottom, e, e);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(br as HGDIOBJ);
            DeleteObject(pen as HGDIOBJ);
            let of = SelectObject(hdc, if selected { self.fonts.get().bold } else { self.fonts.get().ui } as HGDIOBJ);
            SetTextColor(hdc, text);
            let t = w(labels.get(i).map_or("", |s| s.as_str()));
            let mut tr = RECT { left: r.left + self.s(10), top: r.top, right: r.right - self.s(10), bottom: r.bottom };
            DrawTextW(hdc, t.as_ptr(), (t.len() - 1) as i32, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            SelectObject(hdc, of);
        }
        // the "+" pill: dashed outline
        let r = self.plus_rect.get();
        if r.right > r.left {
            let pen = CreatePen(PS_DOT, 1, p.sub_fg);
            let (ob, op) = (SelectObject(hdc, GetStockObject(NULL_BRUSH)), SelectObject(hdc, pen as HGDIOBJ));
            RoundRect(hdc, r.left, r.top, r.right, r.bottom, e, e);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(pen as HGDIOBJ);
            let of = SelectObject(hdc, self.fonts.get().ui as HGDIOBJ);
            SetTextColor(hdc, p.sub_fg);
            let t = w(&self.plus_text.borrow());
            let mut tr = r;
            DrawTextW(hdc, t.as_ptr(), (t.len() - 1) as i32, &mut tr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(hdc, of);
        }
    }

    /// The tab under a client point: Some(Some(name)) a tab ("" = Main), Some(None) the "+" pill.
    pub(super) fn tab_at(&self, x: i32, y: i32) -> Option<Option<String>> {
        let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if inside(&self.plus_rect.get()) {
            return Some(None);
        }
        self.tab_rects.borrow().iter().find(|(_, r)| inside(r)).map(|(n, _)| Some(n.clone()))
    }

    pub(super) fn select_tab(&self, name: &str) {
        if self.current_tab().eq_ignore_ascii_case(name) {
            return;
        }
        self.data.borrow_mut().settings.tab = name.to_string();
        self.persist();
        self.render();
        self.refresh_tabs();
        let (n, u) = {
            let d = self.data.borrow();
            let i = if name.is_empty() { 0 } else { find_tab(&d.settings.tabs, name).map_or(0, |i| i + 1) };
            tab_stats(&d.projects, &d.settings.tabs).get(i).copied().unwrap_or((0, 0))
        };
        let label = if name.is_empty() { MAIN_TAB } else { name };
        self.set_status(&format!("{}: {}, {}. Check for updates checks this tab.", label, plural(n, "project"), plural(u, "update")));
    }

    /// Ctrl+Tab / Ctrl+Shift+Tab: the next / previous tab.
    pub(super) fn cycle_tab(&self, back: bool) {
        let names: Vec<String> = std::iter::once(String::new()).chain(self.data.borrow().settings.tabs.iter().map(|t| t.name.clone())).collect();
        if names.len() < 2 {
            return;
        }
        let cur = self.current_tab();
        let i = names.iter().position(|n| n.eq_ignore_ascii_case(&cur)).unwrap_or(0);
        let j = if back { (i + names.len() - 1) % names.len() } else { (i + 1) % names.len() };
        self.select_tab(&names[j].clone());
    }

    /// Ask for a name and add a tab. Returns its name.
    pub(super) fn new_tab(&self) -> Option<String> {
        if self.data.borrow().settings.tabs.len() >= MAX_TABS {
            message_box(self.hwnd.get(), &format!("You can have up to {} tabs.", MAX_TABS), MB_OK | MB_ICONINFORMATION);
            return None;
        }
        loop {
            let typed = dialogs::show_name_box(
                self, self.hwnd.get(), "New tab", "Name of the new tab:", "",
                "Move projects into it with right-click > Move to tab; they leave Main. New projects go into the tab shown. Each tab is checked for updates on its own.",
                "Add",
            )?;
            let r = add_tab(&mut self.data.borrow_mut().settings.tabs, &typed);
            match r {
                Ok(name) => {
                    self.persist();
                    self.refresh_tabs();
                    return Some(name);
                }
                Err(e) => message_box(self.hwnd.get(), &e, MB_OK | MB_ICONINFORMATION),
            };
        }
    }

    /// Right-click menu of a tab ("" = Main) at screen point (x, y).
    pub(super) fn tab_menu(&self, name: &str, x: i32, y: i32) {
        const C_CHECK: u32 = 1;
        const C_RENAME: u32 = 2;
        const C_LEFT: u32 = 3;
        const C_RIGHT: u32 = 4;
        const C_DELETE: u32 = 5;
        const C_NEW: u32 = 6;
        const C_CHECK_ALL: u32 = 7;
        const C_RULE: u32 = 8;
        const C_COLOR: u32 = 100;
        let hwnd = self.hwnd.get();
        let (pos, count, color, rule) = {
            let d = self.data.borrow();
            let i = find_tab(&d.settings.tabs, name);
            (i, d.settings.tabs.len(), i.map_or(usize::MAX, |i| d.settings.tabs[i].color), i.map(|i| d.settings.tabs[i].tags.clone()).unwrap_or_default())
        };
        let mut swatches = Vec::new();
        let cmd = unsafe {
            let menu = CreatePopupMenu();
            let add = |m: HMENU, id: u32, text: &str, flags: u32| {
                AppendMenuW(m, MF_STRING | flags, id as usize, w(text).as_ptr());
            };
            if name.is_empty() {
                let grey = if self.busy.get() { MF_GRAYED } else { 0 };
                add(menu, C_CHECK, "Check this tab", grey);
                add(menu, C_CHECK_ALL, "Check all projects (every tab)", grey);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                add(menu, C_NEW, "New tab...", 0);
            } else {
                add(menu, C_CHECK, "Check this tab", if self.busy.get() { MF_GRAYED } else { 0 });
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                add(menu, C_RENAME, "Rename...", 0);
                let colors = CreatePopupMenu();
                for (i, c) in TAG_COLOR_NAMES.iter().enumerate() {
                    // the swatch takes the check mark's place, so the current colour says so in words
                    let label = if i == color { format!("{} (current)", c) } else { c.to_string() };
                    add(colors, C_COLOR + i as u32, &label, if i == color { MF_CHECKED } else { 0 });
                    // a swatch of the tab's own (deep) shade
                    let bmp = self.swatch_rgb(hex(tab_rgb(i)));
                    if !bmp.is_null() {
                        let mut mi: MENUITEMINFOW = std::mem::zeroed();
                        mi.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
                        mi.fMask = MIIM_BITMAP;
                        mi.hbmpItem = bmp;
                        SetMenuItemInfoW(colors, C_COLOR + i as u32, 0, &mi);
                        swatches.push(bmp);
                    }
                }
                AppendMenuW(menu, MF_POPUP, colors as usize, w("Color").as_ptr());
                let rule_text = if rule.is_empty() { "Tab rule...".to_string() } else { format!("Tab rule: {}...", rule.join(", ").replace('&', "&&")) };
                add(menu, C_RULE, &rule_text, if rule.is_empty() { 0 } else { MF_CHECKED });
                add(menu, C_LEFT, "Move left", if pos == Some(0) { MF_GRAYED } else { 0 });
                add(menu, C_RIGHT, "Move right", if pos.map_or(true, |p| p + 1 >= count) { MF_GRAYED } else { 0 });
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                add(menu, C_DELETE, "Delete tab...", 0);
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                add(menu, C_NEW, "New tab...", 0);
            }
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, hwnd, null()) as u32;
            DestroyMenu(menu);
            for b in &swatches {
                DeleteObject(*b as HGDIOBJ);
            }
            cmd
        };
        match cmd {
            C_CHECK => {
                self.select_tab(name);
                self.check_updates();
            }
            C_CHECK_ALL => self.check_projects(None),
            C_NEW => {
                if let Some(n) = self.new_tab() {
                    self.select_tab(&n);
                }
            }
            C_RENAME => loop {
                let typed = match dialogs::show_name_box(self, hwnd, "Rename tab", &format!("New name for the tab \"{}\":", name), name, "Its projects stay in it.", "Rename") {
                    Some(t) => t,
                    None => break,
                };
                let r = {
                    let mut d = self.data.borrow_mut();
                    let d = &mut *d;
                    let r = rename_tab(&mut d.settings.tabs, &mut d.projects, name, &typed);
                    if let Ok(new) = &r {
                        if d.settings.tab.eq_ignore_ascii_case(name) {
                            d.settings.tab = new.clone();
                        }
                    }
                    r
                };
                match r {
                    Ok(new) => {
                        self.persist();
                        self.refresh_tabs();
                        self.set_status(&format!("Tab renamed to {}.", new));
                        break;
                    }
                    Err(e) => {
                        message_box(hwnd, &e, MB_OK | MB_ICONINFORMATION);
                    }
                }
            },
            C_RULE => self.edit_tab_rule(name),
            C_LEFT | C_RIGHT => {
                shift_tab(&mut self.data.borrow_mut().settings.tabs, name, if cmd == C_LEFT { -1 } else { 1 });
                self.persist();
                self.refresh_tabs();
            }
            C_DELETE => {
                let n = tab_keys(&self.data.borrow().projects, name).len();
                let text = format!("Delete the tab \"{}\"?\n\nIts {} go back to Main; only the tab goes.", name, plural(n, "project"));
                if message_box(hwnd, &text, MB_YESNO | MB_ICONQUESTION) == IDYES {
                    {
                        let mut d = self.data.borrow_mut();
                        let d = &mut *d;
                        delete_tab(&mut d.settings.tabs, &mut d.projects, name);
                        if d.settings.tab.eq_ignore_ascii_case(name) {
                            d.settings.tab.clear();
                        }
                    }
                    self.persist();
                    self.render();
                    self.refresh_tabs();
                    self.set_status(&format!("Tab \"{}\" deleted.", name));
                }
            }
            c if (C_COLOR..C_COLOR + TAG_COLOR_NAMES.len() as u32).contains(&c) => {
                set_tab_color(&mut self.data.borrow_mut().settings.tabs, name, (c - C_COLOR) as usize);
                self.persist();
                self.refresh_tabs();
            }
            _ => {}
        }
    }

    /// Tab menu > Tab rule: the tags that move projects from Main into this tab. Saving applies the
    /// rule to the projects in Main right away.
    pub(super) fn edit_tab_rule(&self, name: &str) {
        let hwnd = self.hwnd.get();
        let now = {
            let d = self.data.borrow();
            find_tab(&d.settings.tabs, name).map(|i| d.settings.tabs[i].tags.join(", ")).unwrap_or_default()
        };
        let Some(typed) = dialogs::show_text_box(
            self, hwnd, &format!("Tab rule for {}", name), "Tags that move a project from Main into this tab:", &now,
            "Separate tags with commas; leave empty for no rule. The rule applies when a project gets the tag (Edit tags, tag rules, adding, star sync, import), and to the projects in Main now. Projects you put in another tab yourself stay there.",
            "Save",
        ) else {
            return;
        };
        let result = {
            let mut d = self.data.borrow_mut();
            let d = &mut *d;
            set_tab_tags(&mut d.settings.tabs, name, &typed).map(|tags| (tags, apply_tab_rules(&mut d.projects, &d.settings.tabs, None)))
        };
        match result {
            Ok((tags, moved)) => {
                self.persist();
                self.render();
                self.refresh_tabs();
                if tags.is_empty() {
                    self.set_status(&format!("The tab {} has no rule now.", name));
                } else {
                    self.set_status(&format!("Tab rule saved: projects tagged {} move into {}. {} moved from Main now.", tags.join(", "), name, plural(moved, "project")));
                }
            }
            Err(e) => {
                message_box(hwnd, &e, MB_OK | MB_ICONINFORMATION);
            }
        }
    }

    /// The list menu's "Move to tab" submenu (ids M_MOVE_*).
    pub(super) unsafe fn move_submenu(&self, keys: &[String]) -> HMENU {
        let sub = CreatePopupMenu();
        let d = self.data.borrow();
        let tab_of = |k: &String| d.projects.iter().find(|p| project_key(p) == *k).and_then(|p| p.tab.clone());
        let first = keys.first().map(tab_of).unwrap_or(None);
        let same = keys.iter().all(|k| tab_of(k) == first);
        let checked = |b: bool| if b { MF_CHECKED } else { 0 };
        AppendMenuW(sub, MF_STRING | checked(same && first.is_none()), M_MOVE_NONE as usize, w(MAIN_TAB).as_ptr());
        if !d.settings.tabs.is_empty() {
            AppendMenuW(sub, MF_SEPARATOR, 0, null());
        }
        for (i, t) in d.settings.tabs.iter().enumerate() {
            let on = same && first.as_deref().is_some_and(|f| f.eq_ignore_ascii_case(&t.name));
            AppendMenuW(sub, MF_STRING | checked(on), (M_MOVE_BASE + i as u32) as usize, w(&t.name.replace('&', "&&")).as_ptr());
        }
        AppendMenuW(sub, MF_SEPARATOR, 0, null());
        AppendMenuW(sub, MF_STRING, M_MOVE_NEW as usize, w("New tab...").as_ptr());
        sub
    }

    /// Run a "Move to tab" choice for the selected projects.
    pub(super) fn move_selected_to(&self, cmd: u32) {
        let keys = self.selected_keys();
        if keys.is_empty() {
            return;
        }
        let target = match cmd {
            M_MOVE_NONE => String::new(),
            M_MOVE_NEW => match self.new_tab() {
                Some(n) => n,
                None => return,
            },
            c => match self.data.borrow().settings.tabs.get((c - M_MOVE_BASE) as usize) {
                Some(t) => t.name.clone(),
                None => return,
            },
        };
        let n = {
            let mut d = self.data.borrow_mut();
            let d = &mut *d;
            move_to_tab(&mut d.projects, &d.settings.tabs, &keys, &target)
        };
        self.persist();
        self.render();
        self.refresh_tabs();
        let dest = if target.is_empty() { MAIN_TAB.to_string() } else { format!("the tab {}", target) };
        self.set_status(&format!("Moved {} to {}.", plural(n, "project"), dest));
    }
}

/// "Games" or "Games · 3" (3 updates); "Main" for the built-in tab.
fn tab_label(name: &str, (_, updates): (usize, usize)) -> String {
    let n = if name.is_empty() { MAIN_TAB } else { name };
    if updates > 0 { format!("{} \u{b7} {}", n, updates) } else { n.to_string() }
}
