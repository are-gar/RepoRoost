//! The tag parts of the main window: tag pills in the list (drawing, hover, clicks, menus),
//! the tags-only search with its suggestion list, editing / renaming / deleting / colouring
//! tags, and the smooth pill drawing shared with the Edit tags window.

use super::*;

/// (background, text) of a tag chip for palette slot `i` (see `tag_slot`). One palette for light
/// and dark mode, so a tag looks the same in both: bright, softly saturated pills with dark text
/// of the same hue (text contrast 5.3:1 or better; clearly visible on the dark background too).
pub fn tag_chip_colors(_dark: bool, i: usize) -> (u32, u32) {
    const N: usize = TAG_COLOR_NAMES.len();
    const PALETTE: [(u32, u32); N] = [
        (0xa7e3b0, 0x14532d), // green
        (0xfbd38d, 0x6b4000), // amber
        (0xa9cdf7, 0x123f7a), // blue
        (0xcdb9f5, 0x45247f), // purple
        (0xf6a8b4, 0x7f1d2d), // red
        (0x9ee0d6, 0x0b4f48), // teal
        (0xfbbf94, 0x7c3410), // orange
        (0xd1d5db, 0x374151), // grey
        (0xf7e48a, 0x5c4a00), // yellow
        (0xf5b2dc, 0x7a1650), // pink
        (0xb9bff5, 0x2a2f80), // indigo
        (0xdcc3a8, 0x5a3818), // brown
    ];
    let (bg, fg) = PALETTE[i % N];
    (hex(bg), hex(fg))
}

/// Subclass of the tag list under the search box: outlines the tag under the mouse.
pub(super) unsafe extern "system" fn suggest_sub(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let ap = APP.load(Ordering::SeqCst);
    if !ap.is_null() {
        let app = &*ap;
        match msg {
            WM_MOUSEMOVE => {
                // LB_ITEMFROMPOINT: low word = item, high word = 1 when the point is outside every item
                let r = SendMessageW(hwnd, LB_ITEMFROMPOINT, 0, lp) as u32;
                app.update_suggest_hover(if r >> 16 != 0 { -1 } else { (r & 0xFFFF) as isize });
            }
            WM_MOUSELEAVE => app.update_suggest_hover(-1),
            _ => {}
        }
    }
    windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wp, lp)
}

/// Where the pills of a Tags cell go: (pill, tag index) for each pill shown, and the "+n more"
/// label (its rectangle, its text, the index of the first hidden tag).
pub(super) type ChipLayout = (Vec<(RECT, usize)>, Option<(RECT, String, usize)>);

impl App {
    /// Find where a capital letter's ink sits in a line of the UI font (draw "H", look at the pixels),
    /// so pill text can be centred on the letters themselves; see `pill_text_top`.
    pub(super) fn measure_caps(&self) {
        unsafe {
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            let mut tm: TEXTMETRICW = std::mem::zeroed();
            let old_font = SelectObject(mem, self.fonts.get().ui as HGDIOBJ);
            GetTextMetricsW(mem, &mut tm);
            let (wd, ht) = (tm.tmMaxCharWidth.max(8) * 2, tm.tmHeight.max(1));
            let bmp = CreateCompatibleBitmap(screen, wd, ht);
            let old_bmp = SelectObject(mem, bmp as HGDIOBJ);
            let white = CreateSolidBrush(hex(0xffffff));
            FillRect(mem, &RECT { left: 0, top: 0, right: wd, bottom: ht }, white);
            DeleteObject(white as HGDIOBJ);
            SetBkMode(mem, TRANSPARENT as i32);
            SetTextColor(mem, 0);
            let h = w("H");
            TextOutW(mem, 2, 0, h.as_ptr(), 1);
            // a pixel counts as ink when it is more than half dark (ClearType edges are tinted)
            let rows = ink_rows(ht, |y| (0..wd).any(|x| (GetPixel(mem, x, y) & 0xFF) < 128));
            if let Some(r) = rows {
                self.cap_box.set(r);
            }
            self.line_h.set(ht);
            SelectObject(mem, old_bmp);
            SelectObject(mem, old_font);
            DeleteObject(bmp as HGDIOBJ);
            DeleteDC(mem);
            ReleaseDC(null_mut(), screen);
        }
    }

    /// Draw pill text (UI font already selected) between `left` and `right`, its capitals centred
    /// in `chip` vertically. `align`: DT_CENTER or DT_LEFT.
    pub unsafe fn draw_pill_text(&self, hdc: HDC, text: &str, left: i32, right: i32, chip: RECT, align: u32) {
        let (ct, cb) = self.cap_box.get();
        let top = pill_text_top(chip.top, chip.bottom - chip.top, ct, cb);
        let t = w(text);
        let mut tr = RECT { left, top, right, bottom: top + self.line_h.get() };
        DrawTextW(hdc, t.as_ptr(), -1, &mut tr, align | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
    }

    /// Switch the search box between "names, repositories and tags" and "tags only". `focus`: put
    /// the caret in the box (the tag list then drops down at once).
    pub(super) fn set_search_mode(&self, tags: bool, focus: bool) {
        let changed = self.tags_mode.replace(tags) != tags;
        if self.data.borrow().settings.search_tags != tags {
            self.data.borrow_mut().settings.search_tags = tags; // remembered for the next start
            self.persist();
        }
        unsafe {
            let c = self.ctl.get();
            let cue = if tags { "Type a tag (several: separate with commas)" } else { "Search names, repositories, sources and tags" };
            let cue = w(cue);
            SendMessageW(c.filter, EM_SETCUEBANNER, 1, cue.as_ptr() as isize); // the box keeps its own copy
            InvalidateRect(GetDlgItem(self.hwnd.get(), ID_FMODE), null(), 1);
            if focus {
                SetFocus(c.filter);
                SendMessageW(c.filter, EM_SETSEL, usize::MAX, -1);
            }
        }
        if changed {
            self.render();
        }
        self.update_suggestions();
    }

    /// Put text in the search box without opening the tag list.
    pub(super) fn set_filter_text(&self, text: &str) {
        self.setting_filter.set(true);
        unsafe {
            let f = self.ctl.get().filter;
            SetWindowTextW(f, w(text).as_ptr());
            SendMessageW(f, EM_SETSEL, usize::MAX, -1);
            KillTimer(self.hwnd.get(), TIMER_FILTER);
        }
        self.setting_filter.set(false);
        self.hide_suggestions();
    }

    pub(super) fn hide_suggestions(&self) {
        unsafe {
            let sg = self.suggest.get();
            if !sg.is_null() && IsWindowVisible(sg) != 0 {
                ShowWindow(sg, SW_HIDE);
            }
        }
    }

    pub(super) fn suggestions_visible(&self) -> bool {
        let sg = self.suggest.get();
        !sg.is_null() && unsafe { IsWindowVisible(sg) } != 0
    }

    /// Fill and show the tag list under the search box (tags-only mode, while the box has the
    /// focus), or hide it when there is nothing to offer.
    pub(super) fn update_suggestions(&self) {
        unsafe {
            let (c, sg) = (self.ctl.get(), self.suggest.get());
            if sg.is_null() {
                return;
            }
            if !self.tags_mode.get() || GetFocus() != c.filter {
                self.hide_suggestions();
                return;
            }
            let items = tag_suggestions(&self.data.borrow().projects, &self.filter_query());
            if items.is_empty() {
                self.hide_suggestions();
                return;
            }
            SendMessageW(sg, WM_SETREDRAW, 0, 0);
            SendMessageW(sg, LB_RESETCONTENT, 0, 0);
            self.suggest_hover.set(-1);
            for (t, _) in &items {
                SendMessageW(sg, LB_ADDSTRING, 0, w(t).as_ptr() as isize);
            }
            SendMessageW(sg, WM_SETREDRAW, 1, 0);
            let n = items.len() as i32;
            *self.suggest_items.borrow_mut() = items;
            let ff = self.filter_frame.get();
            let h = self.s(ROW_H) * n.min(SUGGEST_ROWS) + 2;
            SetWindowPos(sg, HWND_TOP, ff.left, ff.bottom + self.s(2), ff.right - ff.left, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            InvalidateRect(sg, null(), 1);
        }
    }

    /// Use suggestion `i`: it replaces the tag being typed, and the list closes.
    pub(super) fn apply_suggestion(&self, i: usize) {
        let tag = match self.suggest_items.borrow().get(i) {
            Some((t, _)) => t.clone(),
            None => return,
        };
        let text = complete_tag_query(&self.filter_query(), &tag);
        self.set_filter_text(&text);
        unsafe { SetFocus(self.ctl.get().filter) };
        self.render();
    }

    /// Keys typed in the search box while the tag list is open: Up / Down pick, Enter takes, Esc
    /// closes the list. True if the key was used.
    pub(super) unsafe fn suggest_key(&self, key: usize) -> bool {
        let sg = self.suggest.get();
        let n = SendMessageW(sg, LB_GETCOUNT, 0, 0);
        let cur = SendMessageW(sg, LB_GETCURSEL, 0, 0);
        match key as u16 {
            VK_DOWN => {
                SendMessageW(sg, LB_SETCURSEL, if cur < 0 { 0 } else { (cur + 1).min(n - 1) } as usize, 0);
                true
            }
            VK_UP => {
                SendMessageW(sg, LB_SETCURSEL, (cur - 1).max(0) as usize, 0);
                true
            }
            VK_RETURN if cur >= 0 => {
                self.apply_suggestion(cur as usize);
                true
            }
            VK_ESCAPE => {
                self.hide_suggestions();
                true
            }
            _ => false,
        }
    }

    /// One row of the tag list: the tag as a pill, how many projects have it on the right.
    pub(super) unsafe fn draw_suggestion(&self, dis: &DRAWITEMSTRUCT) {
        let p = self.pal();
        let hdc = dis.hDC;
        let rc = dis.rcItem;
        let selected = dis.itemState & ODS_SELECTED != 0;
        let back = if selected { p.btn_active } else { p.field };
        let br = CreateSolidBrush(back);
        FillRect(hdc, &rc, br);
        DeleteObject(br as HGDIOBJ);
        let item = self.suggest_items.borrow().get(dis.itemID as usize).cloned();
        let (tag, n) = match item {
            Some(x) => x,
            None => return,
        };
        let old = SelectObject(hdc, self.fonts.get().ui as HGDIOBJ);
        let count = w(&format!("{} project{}", n, if n == 1 { "" } else { "s" }));
        let count_w = self.text_width(hdc, &format!("{} projects", n)) + self.s(10);
        let pad = self.s(6);
        let chip_h = (rc.bottom - rc.top) - self.s(8);
        let top = rc.top + ((rc.bottom - rc.top) - chip_h) / 2;
        let chip_w = (self.text_width(hdc, &tag) + self.s(16)).min(rc.right - rc.left - 2 * pad - count_w).max(self.s(30));
        let hover = self.suggest_hover.get() == dis.itemID as isize;
        self.draw_chip(hdc, RECT { left: rc.left + pad, top, right: rc.left + pad + chip_w, bottom: top + chip_h }, &tag, back, hover);
        SetTextColor(hdc, p.sub_fg);
        let mut cr = RECT { left: rc.right - count_w, top: rc.top, right: rc.right - pad, bottom: rc.bottom };
        DrawTextW(hdc, count.as_ptr(), -1, &mut cr, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(hdc, old);
    }

    /// Edit the tags of the selected projects in a small window. With several projects selected the
    /// box shows the tags they all share; see `apply_tag_edit` for how the change is applied.
    pub(super) fn edit_tags(&self) {
        let keys = self.selected_keys();
        if keys.is_empty() {
            self.set_status("Select one or more projects first.");
            return;
        }
        let (shown, title, known, topics) = {
            let d = self.data.borrow();
            let sel: Vec<&Project> = d.projects.iter().filter(|p| keys.contains(&project_key(p))).collect();
            let title = if sel.len() == 1 { format!("Tags for {}", display_name(sel[0])) } else { format!("Tags for {} projects", sel.len()) };
            // the selection's topics, offered as one-click tags
            let topics = clean_tags(sel.iter().flat_map(|p| p.topics.iter().map(|t| t.as_str())));
            (common_tags(&sel), title, all_tags(&d.projects), topics)
        };
        let typed = match dialogs::show_tags(self, &title, &shown, keys.len(), &known, &topics) {
            Some(t) => t,
            None => return,
        };
        let changed = {
            let mut d = self.data.borrow_mut();
            d.projects.iter_mut().filter(|p| keys.contains(&project_key(p))).map(|p| apply_tag_edit(p, &shown, &typed)).filter(|&c| c).count()
        };
        if changed == 0 {
            self.set_status("Tags unchanged.");
            return;
        }
        // tab rules: projects in Main that now carry a rule's tag move into its tab
        let moved = {
            let mut d = self.data.borrow_mut();
            let d = &mut *d;
            apply_tab_rules(&mut d.projects, &d.settings.tabs, Some(&keys))
        };
        self.persist();
        self.render();
        let also = if moved > 0 { format!(" Tab rules moved {} into their tabs.", plural(moved, "project")) } else { String::new() };
        self.set_status(&format!("Tags updated for {} project(s).{}", changed, also));
    }

    /// Ask for a new name for `old` and apply it to every project with that tag. The search box and
    /// the Show filter follow the rename, so a view filtered by the tag stays on it.
    /// Rename a tag in every project (asks for the new name in a window owned by `owner`).
    /// Returns the new name if anything changed.
    pub fn rename_tag_everywhere(&self, old: &str, owner: HWND) -> Option<String> {
        let old_l = old.to_lowercase();
        let count = self.data.borrow().projects.iter().filter(|p| p.tags.iter().any(|t| t.to_lowercase() == old_l)).count();
        let new = dialogs::show_rename_tag(self, owner, old, count)?;
        let new_l = new.to_lowercase();
        let merged = new_l != old_l && all_tags(&self.data.borrow().projects).iter().any(|(t, _)| t.to_lowercase() == new_l);
        let changed = {
            let mut d = self.data.borrow_mut();
            let n = rename_tag(&mut d.projects, old, &new);
            if n > 0 {
                move_tag_color(&mut d.settings.tag_colors, old, &new, merged);
            }
            n
        };
        if changed == 0 {
            self.set_status("Tag unchanged.");
            return None;
        }
        // keep a view that was filtered by the old tag on the renamed one
        let kind = self.filter_kind.borrow().clone();
        if kind.strip_prefix("tag:").is_some_and(|t| t.to_lowercase() == old_l) {
            *self.filter_kind.borrow_mut() = format!("tag:{}", new);
            unsafe { InvalidateRect(GetDlgItem(self.hwnd.get(), ID_FKIND), null(), 1) };
        }
        if self.tags_mode.get() && tag_terms(&self.filter_query()).contains(&old_l) {
            let nq = rename_in_query(&self.filter_query(), old, &new);
            self.set_filter_text(&nq);
        }
        self.persist();
        self.render();
        let how = if merged { "merged into" } else { "renamed to" };
        self.set_status(&format!("Tag \"{}\" {} \"{}\" in {} project(s).", old, how, new, changed));
        Some(new)
    }

    /// Palette slot of a tag: the colour picked for it, else its automatic one.
    pub fn tag_slot(&self, tag: &str) -> usize {
        tag_slot(tag, &self.data.borrow().settings.tag_colors)
    }

    /// A small smooth pill in palette colour `slot` for a menu item: a 32-bit bitmap with
    /// transparent corners (premultiplied alpha, which menus draw properly). The caller deletes it.
    pub unsafe fn swatch_bitmap(&self, slot: usize) -> HBITMAP {
        self.swatch_rgb(tag_chip_colors(self.dark.get(), slot).0)
    }

    /// A small smooth pill swatch of colour `bg` (a COLORREF) for a menu item. The caller deletes it.
    pub unsafe fn swatch_rgb(&self, bg: u32) -> HBITMAP {
        let (wd, ht) = (self.s(26), self.s(13));
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = wd;
        bi.bmiHeader.biHeight = -ht; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits: *mut std::ffi::c_void = null_mut();
        let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            return bmp;
        }
        let (r, g, b) = (bg & 0xFF, (bg >> 8) & 0xFF, (bg >> 16) & 0xFF); // COLORREF is 0x00BBGGRR
        let px = std::slice::from_raw_parts_mut(bits as *mut u32, (wd * ht) as usize);
        for (p, a) in px.iter_mut().zip(pill_coverage(wd as usize, ht as usize)) {
            let a = a as u32;
            *p = (a << 24) | ((r * a / 255) << 16) | ((g * a / 255) << 8) | (b * a / 255);
        }
        bmp
    }

    /// The colour menu of a tag: "Automatic", then every palette colour with its swatch; the
    /// current choice is checked. Item ids: `base` + slot, `base` + COLOR_AUTO. Returns the menu and
    /// the swatch bitmaps (delete them after the menu closes).
    pub unsafe fn color_menu(&self, tag: &str, base: u32) -> (HMENU, Vec<HBITMAP>) {
        let menu = CreatePopupMenu();
        let picked = self.data.borrow().settings.tag_colors.get(&tag.to_lowercase()).copied();
        let auto_name = TAG_COLOR_NAMES[tag_color(tag)];
        let auto_text = format!("Automatic ({})", auto_name);
        AppendMenuW(menu, MF_STRING | if picked.is_none() { MF_CHECKED } else { 0 }, (base + COLOR_AUTO) as usize, w(&auto_text).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let mut bmps = Vec::new();
        for (slot, name) in TAG_COLOR_NAMES.iter().enumerate() {
            let id = base + slot as u32;
            AppendMenuW(menu, MF_STRING | if picked == Some(slot) { MF_CHECKED } else { 0 }, id as usize, w(name).as_ptr());
            let bmp = self.swatch_bitmap(slot);
            if !bmp.is_null() {
                let mut mi: MENUITEMINFOW = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
                mi.fMask = MIIM_BITMAP;
                mi.hbmpItem = bmp;
                SetMenuItemInfoW(menu, id, 0, &mi);
                bmps.push(bmp);
            }
        }
        (menu, bmps)
    }

    /// Apply a colour-menu choice (`pick` = palette slot, or COLOR_AUTO) to a tag everywhere.
    pub fn color_command(&self, tag: &str, pick: u32) {
        let slot = if pick == COLOR_AUTO { None } else { Some(pick as usize) };
        if slot.is_some_and(|s| s >= TAG_COLOR_NAMES.len()) {
            return;
        }
        set_tag_color(&mut self.data.borrow_mut().settings.tag_colors, tag, slot);
        self.persist();
        self.render();
        unsafe { InvalidateRect(self.suggest.get(), null(), 1) };
        let what = match slot {
            Some(s) => TAG_COLOR_NAMES[s].to_string(),
            None => format!("automatic ({})", TAG_COLOR_NAMES[tag_color(tag)]),
        };
        self.set_status(&format!("Tag \"{}\" is now {}.", tag, what.to_lowercase()));
    }

    /// Take a tag off every project (after asking, in a box owned by `owner`), with its colour. A
    /// filter on the tag is dropped. Returns whether it was deleted.
    pub fn delete_tag_everywhere(&self, tag: &str, owner: HWND) -> bool {
        let l = tag.to_lowercase();
        let count = self.data.borrow().projects.iter().filter(|p| p.tags.iter().any(|t| t.to_lowercase() == l)).count();
        let q = format!("Delete the tag \"{}\" from {} project{}?\n\nThe projects stay in the list; only the tag is removed.", tag, count, if count == 1 { "" } else { "s" });
        if message_box(owner, &q, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES {
            return false;
        }
        let n = {
            let mut d = self.data.borrow_mut();
            set_tag_color(&mut d.settings.tag_colors, tag, None);
            delete_tag(&mut d.projects, tag)
        };
        if self.filter_kind.borrow().strip_prefix("tag:").is_some_and(|t| t.to_lowercase() == l) {
            *self.filter_kind.borrow_mut() = "all".to_string();
            unsafe { InvalidateRect(GetDlgItem(self.hwnd.get(), ID_FKIND), null(), 1) };
        }
        if self.tags_mode.get() && tag_terms(&self.filter_query()).contains(&l) {
            let nq = remove_from_query(&self.filter_query(), tag);
            self.set_filter_text(&nq);
        }
        self.persist();
        self.render();
        self.set_status(&format!("Tag \"{}\" deleted from {} project(s).", tag, n));
        true
    }

    /// Take `tag` off the projects with these keys only (no question: it is easy to add back).
    pub(super) fn remove_tag(&self, keys: &[String], tag: &str) {
        let n = remove_tag_from(&mut self.data.borrow_mut().projects, keys, tag);
        if n == 0 {
            return;
        }
        self.persist();
        self.render();
        let whom = if n == 1 {
            let d = self.data.borrow();
            d.projects.iter().find(|p| keys.contains(&project_key(p))).map(display_name).unwrap_or_default()
        } else {
            format!("{} projects", n)
        };
        self.set_status(&format!("Removed the tag \"{}\" from {}.", tag, whom));
    }

    /// Right-click on a tag pill in list row `row`: show only that tag, colour it, take it off this
    /// project (or off every selected project, when the row is part of the selection), or open
    /// Tag settings (renaming and deleting a tag in every project live there, out of easy reach).
    pub(super) unsafe fn pill_menu(&self, tag: &str, row: usize) {
        let row_key = {
            let (data, view) = (self.data.borrow(), self.view.borrow());
            view.get(row).and_then(|&i| data.projects.get(i)).map(project_key)
        };
        let row_key = match row_key {
            Some(k) => k,
            None => return,
        };
        let selected = self.selected_keys();
        let l = tag.to_lowercase();
        let targets: Vec<String> = if selected.len() > 1 && selected.contains(&row_key) {
            let d = self.data.borrow();
            d.projects.iter().filter(|p| selected.contains(&project_key(p)) && p.tags.iter().any(|t| t.to_lowercase() == l)).map(project_key).collect()
        } else {
            vec![row_key]
        };
        let menu = CreatePopupMenu();
        let shown = tag.replace('&', "&&");
        AppendMenuW(menu, MF_STRING, M_PILL_SHOW as usize, w(&format!("Show only \"{}\"", shown)).as_ptr());
        let (cm, swatches) = self.color_menu(tag, M_PILL_COLOR);
        AppendMenuW(menu, MF_POPUP, cm as usize, w("Color").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        let remove = if targets.len() > 1 { format!("Remove \"{}\" from {} selected projects", shown, targets.len()) } else { format!("Remove \"{}\" from this project", shown) };
        AppendMenuW(menu, MF_STRING, M_PILL_DELETE as usize, w(&remove).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, M_PILL_RENAME as usize, w("Tag settings...").as_ptr());
        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, self.hwnd.get(), null()) as u32;
        DestroyMenu(menu);
        for b in swatches {
            DeleteObject(b as HGDIOBJ);
        }
        match cmd {
            M_PILL_SHOW => self.filter_by_tag(tag),
            M_PILL_RENAME => crate::dialogs::show_tag_settings(self, self.hwnd.get(), Some(tag)),
            M_PILL_DELETE => self.remove_tag(&targets, tag),
            c if (M_PILL_COLOR..=M_PILL_COLOR + COLOR_AUTO).contains(&c) => self.color_command(tag, c - M_PILL_COLOR),
            _ => {}
        }
    }

    /// The tags of the project in list row `row` (empty if there is none).
    pub(super) fn row_tags(&self, row: usize) -> Vec<String> {
        let (data, view) = (self.data.borrow(), self.view.borrow());
        view.get(row).and_then(|&i| data.projects.get(i)).map(|p| p.tags.clone()).unwrap_or_default()
    }

    /// Where the pills of a Tags cell go: (pill rectangle, tag index) for every pill shown, and the
    /// "+n more" label (its rectangle, its text, the index of the first hidden tag). If not even one
    /// whole pill fits, the first one is shortened instead (its text is cut with "...").
    pub(super) fn chip_layout(&self, hdc: HDC, cell: RECT, tags: &[String]) -> ChipLayout {
        let avail = cell.right - cell.left;
        if tags.is_empty() || avail <= 0 {
            return (Vec::new(), None);
        }
        let (padx, gap) = (self.s(8), self.s(4));
        let cell_h = cell.bottom - cell.top;
        let chip_h = (cell_h - self.s(8)).max(self.s(16)).min(cell_h);
        let chip_top = cell.top + (cell_h - chip_h) / 2;
        let widths: Vec<i32> = tags.iter().map(|t| self.text_width(hdc, t) + 2 * padx).collect();
        let more_w = |n: usize| self.text_width(hdc, &more_label(n));
        let n = tags.len();
        let mut shown = fit_chips(&widths, gap, avail, more_w);
        let mut first_w = widths[0];
        if shown == 0 {
            let label = if n > 1 { more_w(n - 1) + gap } else { 0 };
            let room = avail - label;
            if room >= self.s(40) {
                first_w = room.min(widths[0]);
                shown = 1;
            }
        }
        let mut chips = Vec::new();
        let mut x = cell.left;
        for (i, &natural) in widths.iter().enumerate().take(shown) {
            let wd = if i == 0 { first_w } else { natural };
            chips.push((RECT { left: x, top: chip_top, right: x + wd, bottom: chip_top + chip_h }, i));
            x += wd + gap;
        }
        let more = if shown < n {
            let text = if shown == 0 { format!("{} tags", n) } else { more_label(n - shown) };
            let right = (x + self.text_width(hdc, &text)).min(cell.right);
            Some((RECT { left: x, top: chip_top, right, bottom: chip_top + chip_h }, text, shown))
        } else {
            None
        };
        (chips, more)
    }

    /// Colour of the outline around a hovered tag pill: white in dark mode, near-black in light mode
    /// (white would vanish on the light background).
    pub fn hover_outline(&self) -> u32 {
        if self.dark.get() { hex(0xffffff) } else { self.pal().fg }
    }

    /// A smooth (anti-aliased) pill. GDI draws shapes with jagged edges, so the pill is drawn at
    /// SS times the size into a memory bitmap and shrunk with HALFTONE, which averages the pixels.
    /// `back` is the colour behind the pill, `outline` an optional border colour, and `xmark` an
    /// optional round ✕ button (its rectangle on `hdc`, the circle colour, the cross colour).
    pub unsafe fn paint_pill(&self, hdc: HDC, r: RECT, back: u32, fill: u32, outline: Option<u32>, xmark: Option<(RECT, u32, u32)>) {
        const SS: i32 = 4;
        let (wd, ht) = (r.right - r.left, r.bottom - r.top);
        if wd <= 0 || ht <= 0 {
            return;
        }
        let (bw, bh) = (wd * SS, ht * SS);
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, bw, bh);
        let old_bmp = SelectObject(mem, bmp as HGDIOBJ);
        let px = self.dpi.get() as f64 / 96.0 * SS as f64; // one screen pixel at 100% scaling, in bitmap pixels
        let fill_rect = |c: u32| {
            let b = CreateSolidBrush(c);
            FillRect(mem, &RECT { left: 0, top: 0, right: bw, bottom: bh }, b);
            DeleteObject(b as HGDIOBJ);
        };
        fill_rect(back);
        let old_pen = SelectObject(mem, GetStockObject(NULL_PEN));
        let pill = |inset: i32, c: u32| {
            let b = CreateSolidBrush(c);
            let ob = SelectObject(mem, b as HGDIOBJ);
            let d = bh - 2 * inset;
            RoundRect(mem, inset, inset, bw - inset + 1, bh - inset + 1, d, d);
            SelectObject(mem, ob);
            DeleteObject(b as HGDIOBJ);
        };
        match outline {
            Some(oc) => {
                pill(0, oc);
                pill((1.5 * px).round() as i32, fill);
            }
            None => pill(0, fill),
        }
        if let Some((xr, circle, cross)) = xmark {
            let (l, t) = ((xr.left - r.left) * SS, (xr.top - r.top) * SS);
            let (rr, bb) = ((xr.right - r.left) * SS, (xr.bottom - r.top) * SS);
            let b = CreateSolidBrush(circle);
            let ob = SelectObject(mem, b as HGDIOBJ);
            Ellipse(mem, l, t, rr + 1, bb + 1);
            SelectObject(mem, ob);
            DeleteObject(b as HGDIOBJ);
            // the cross: thick strokes with round ends
            let lb = LOGBRUSH { lbStyle: BS_SOLID, lbColor: cross, lbHatch: 0 };
            let pen = ExtCreatePen((PS_GEOMETRIC | PS_SOLID | PS_ENDCAP_ROUND) as u32, (1.6 * px).round().max(1.0) as u32, &lb, 0, null());
            let op = SelectObject(mem, pen as HGDIOBJ);
            let (cx, cy) = ((l + rr) / 2, (t + bb) / 2);
            let d = (rr - l) * 22 / 100;
            MoveToEx(mem, cx - d, cy - d, null_mut());
            LineTo(mem, cx + d, cy + d);
            MoveToEx(mem, cx + d, cy - d, null_mut());
            LineTo(mem, cx - d, cy + d);
            SelectObject(mem, op);
            DeleteObject(pen as HGDIOBJ);
        }
        SelectObject(mem, old_pen);
        let mode = SetStretchBltMode(hdc, HALFTONE);
        let mut org = POINT { x: 0, y: 0 };
        SetBrushOrgEx(hdc, 0, 0, &mut org); // HALFTONE needs this after the mode change
        StretchBlt(hdc, r.left, r.top, wd, ht, mem, 0, 0, bw, bh, SRCCOPY);
        SetBrushOrgEx(hdc, org.x, org.y, null_mut());
        SetStretchBltMode(hdc, mode);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem);
    }

    /// One pill: rounded background in the tag's colour, the text centred (cut with "..." if needed).
    /// `back` is the colour behind it; `hover` adds the outline.
    pub unsafe fn draw_chip(&self, hdc: HDC, r: RECT, tag: &str, back: u32, hover: bool) {
        let (bg, fg) = tag_chip_colors(self.dark.get(), self.tag_slot(tag));
        self.paint_pill(hdc, r, back, bg, if hover { Some(self.hover_outline()) } else { None }, None);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, fg);
        let pad = self.s(8);
        self.draw_pill_text(hdc, tag, r.left + pad, r.right - pad, r, DT_CENTER);
    }

    /// The Tags cell: one coloured pill per tag, left to right; tags that do not fit are summed up as "+2 more".
    pub(super) unsafe fn draw_tag_chips(&self, hdc: HDC, cell: RECT, row: usize, row_fg: u32, row_bg: u32, selected: bool) {
        let tags = self.row_tags(row);
        let (chips, more) = self.chip_layout(hdc, cell, &tags);
        if chips.is_empty() && more.is_none() {
            return;
        }
        let saved = SaveDC(hdc); // keeps the list's own clipping; restored at the end
        IntersectClipRect(hdc, cell.left, cell.top, cell.right, cell.bottom);
        let hover = self.chip_hover.get();
        for (r, i) in &chips {
            self.draw_chip(hdc, *r, &tags[*i], row_bg, hover == Some((row, *i)));
        }
        if let Some((r, text, _)) = more {
            SetTextColor(hdc, if selected { row_fg } else { self.pal().sub_fg });
            let t = w(&text);
            let mut tr = RECT { left: r.left, top: cell.top, right: cell.right, bottom: cell.bottom };
            DrawTextW(hdc, t.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        }
        RestoreDC(hdc, saved);
    }

    /// What is under point (x, y) of the list: Some((row, Ok(tag index))) on a pill,
    /// Some((row, Err(first hidden index))) on the "+n more" label, None elsewhere.
    pub(super) unsafe fn chip_hit(&self, x: i32, y: i32) -> Option<(usize, Result<usize, usize>)> {
        let c = self.ctl.get();
        let tags_col = COLS.iter().position(|col| col.0 == "tags")?;
        let mut hti: LVHITTESTINFO = std::mem::zeroed();
        hti.pt = POINT { x, y };
        let row = SendMessageW(c.list, LVM_SUBITEMHITTEST, 0, &mut hti as *mut LVHITTESTINFO as isize);
        if row < 0 || hti.iSubItem as usize != tags_col || row as usize >= self.view.borrow().len() {
            return None;
        }
        let mut r: RECT = std::mem::zeroed();
        r.top = tags_col as i32;
        r.left = LVIR_BOUNDS as i32;
        if SendMessageW(c.list, LVM_GETSUBITEMRECT, row as usize, &mut r as *mut RECT as isize) == 0 {
            return None;
        }
        let pad = self.s(6);
        let cell = RECT { left: r.left + pad, top: r.top, right: r.right - pad, bottom: r.bottom - 1 };
        let tags = self.row_tags(row as usize);
        let hdc = GetDC(c.list);
        let (chips, more) = self.chip_layout(hdc, cell, &tags);
        ReleaseDC(c.list, hdc);
        let inside = |r: &RECT| x >= r.left && x < r.right.min(cell.right) && y >= r.top && y < r.bottom;
        if let Some((_, i)) = chips.iter().find(|(r, _)| inside(r)) {
            return Some((row as usize, Ok(*i)));
        }
        match more {
            Some((r, _, first)) if inside(&r) => Some((row as usize, Err(first))),
            _ => None,
        }
    }

    /// The mouse moved over the list (or left it: `at` = None): outline the pill under it.
    pub(super) unsafe fn update_chip_hover(&self, at: Option<(i32, i32)>) {
        let now = at.and_then(|(x, y)| self.chip_hit(x, y)).and_then(|(row, hit)| hit.ok().map(|i| (row, i)));
        let before = self.chip_hover.replace(now);
        if before == now {
            return;
        }
        let list = self.ctl.get().list;
        for row in [before.map(|h| h.0), now.map(|h| h.0)].into_iter().flatten() {
            let mut r: RECT = std::mem::zeroed();
            r.left = LVIR_BOUNDS as i32;
            if SendMessageW(list, LVM_GETITEMRECT, row, &mut r as *mut RECT as isize) != 0 {
                InvalidateRect(list, &r, 0);
            }
        }
        if now.is_some() {
            // ask for WM_MOUSELEAVE so the outline goes away when the mouse leaves the list
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: list, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
    }

    /// The mouse moved over the tag list under the search box (or left it: `item` = -1).
    pub(super) unsafe fn update_suggest_hover(&self, item: isize) {
        let before = self.suggest_hover.replace(item);
        if before == item {
            return;
        }
        let sg = self.suggest.get();
        for i in [before, item] {
            if i >= 0 {
                let mut r: RECT = std::mem::zeroed();
                if SendMessageW(sg, LB_GETITEMRECT, i as usize, &mut r as *mut RECT as isize) != LB_ERR as isize {
                    InvalidateRect(sg, &r, 0);
                }
            }
        }
        if item >= 0 {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: sg, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
    }

    /// A click on a pill shows only the projects with that tag; a click on "+n more" offers the
    /// hidden tags in a menu.
    pub(super) unsafe fn chip_clicked(&self, row: usize, hit: Result<usize, usize>) {
        let tags = self.row_tags(row);
        let tag = match hit {
            Ok(i) => tags.get(i).cloned(),
            Err(first) => {
                let menu = CreatePopupMenu();
                for (i, t) in tags.iter().enumerate().skip(first) {
                    AppendMenuW(menu, MF_STRING, M_CHIPMORE as usize + i, w(&t.replace('&', "&&")).as_ptr());
                }
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, self.hwnd.get(), null()) as u32;
                DestroyMenu(menu);
                if cmd >= M_CHIPMORE { tags.get((cmd - M_CHIPMORE) as usize).cloned() } else { None }
            }
        };
        if let Some(t) = tag {
            self.filter_by_tag(&t);
        }
    }

    /// Show only the projects that have `tag`: tags-only search with the tag in the box, Show: All.
    pub(super) fn filter_by_tag(&self, tag: &str) {
        self.set_search_mode(true, false);
        *self.filter_kind.borrow_mut() = "all".to_string();
        self.set_filter_text(tag);
        unsafe { InvalidateRect(GetDlgItem(self.hwnd.get(), ID_FKIND), null(), 1) };
        self.render();
        self.set_status(&format!("Showing projects tagged \"{}\". Press Esc in the search box or click Clear to show all.", tag));
        *self.filter_note.borrow_mut() = Some(self.filter_state());
    }
}
