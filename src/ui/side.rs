//! The parts of the main window it paints itself (WM_ERASEBKGND), like the rounded search boxes:
//!
//! * the navy **sidebar**: New releases, the tabs, the tags, last check, Sync stars, Import, Export,
//!   Settings and the theme switch;
//! * the **header** above the list: the tab's name and how many projects it holds;
//! * the **details panel** on the right: the selected project, its release and its notes. Its
//!   buttons and the notes box are real child controls laid out over it (see `App::layout`).
//!
//! Clicks arrive as WM_LBUTTONDOWN / WM_CONTEXTMENU on the main window; hover as WM_MOUSEMOVE.

use super::*;

/// A clickable row of the sidebar.
#[derive(Clone, PartialEq)]
pub(super) enum Side {
    NewReleases,
    /// A tab ("" = Main).
    Tab(String),
    NewTab,
    /// A tag chip (filters the list by that tag; right click: its menu).
    Tag(String),
    /// The "No tags" chip in front of the tags (projects without any tag).
    Untagged,
    Stars,
    Import,
    Export,
    Settings,
    Theme,
}

/// Sidebar width at 96 DPI.
pub(super) const SIDE_W: i32 = 224;
/// Details panel width at 96 DPI.
pub(super) const PANEL_W: i32 = 340;

const G_DOWNLOAD: u16 = 0xE896;
pub(super) const G_GLOBE: u16 = 0xE774;
pub(super) const G_NOTES: u16 = 0xE8A5;

/// Two letters for a project's avatar: the first letters of its first two words ("obs-studio" ->
/// "OS", "PowerToys" -> "PT", "ollama" -> "OL").
pub(super) fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut out = String::new();
    match words.as_slice() {
        [] => out.push('?'),
        [one] => {
            let caps: Vec<char> = one.chars().filter(|c| c.is_uppercase()).collect();
            if caps.len() >= 2 {
                out.extend(caps.iter().take(2));
            } else {
                out.extend(one.chars().take(2));
            }
        }
        [a, b, ..] => {
            out.extend(a.chars().take(1));
            out.extend(b.chars().take(1));
        }
    }
    out.to_uppercase()
}

/// A steady colour for a project's avatar (the same name always gets the same one).
pub(super) fn avatar_color(name: &str) -> u32 {
    const COLORS: [u32; 8] = [0x2b2f36, 0x0f6cbd, 0x5b3fa0, 0x1f7a4d, 0xa5144d, 0x8a5a00, 0x1d4f7a, 0x6b3a2e];
    let h = name.bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    hex(COLORS[h as usize % COLORS.len()])
}

impl App {
    // ------------------------------------------------------------------ small drawing helpers
    pub(super) unsafe fn fill_round(&self, hdc: HDC, r: RECT, radius: i32, fill: u32, line: Option<u32>) {
        let br = CreateSolidBrush(fill);
        let pen = CreatePen(PS_SOLID, 1, line.unwrap_or(fill));
        let (ob, op) = (SelectObject(hdc, br as HGDIOBJ), SelectObject(hdc, pen as HGDIOBJ));
        RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(hdc, ob);
        SelectObject(hdc, op);
        DeleteObject(br as HGDIOBJ);
        DeleteObject(pen as HGDIOBJ);
    }

    pub(super) unsafe fn fill_rect(&self, hdc: HDC, r: RECT, color: u32) {
        let br = CreateSolidBrush(color);
        FillRect(hdc, &r, br);
        DeleteObject(br as HGDIOBJ);
    }

    /// Text in `r` with `font` and `color`; `flags` as DrawText. Returns the text's width.
    pub(super) unsafe fn text(&self, hdc: HDC, text: &str, mut r: RECT, font: HFONT, color: u32, flags: u32) -> i32 {
        let old = SelectObject(hdc, font as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, color);
        let t = w(text);
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(hdc, t.as_ptr(), (t.len() - 1) as i32, &mut sz);
        DrawTextW(hdc, t.as_ptr(), (t.len() - 1) as i32, &mut r, flags | DT_NOPREFIX);
        SelectObject(hdc, old);
        sz.cx
    }

    pub(super) unsafe fn text_w(&self, hdc: HDC, text: &str, font: HFONT) -> i32 {
        let old = SelectObject(hdc, font as HGDIOBJ);
        let t = w(text);
        let mut sz = SIZE { cx: 0, cy: 0 };
        GetTextExtentPoint32W(hdc, t.as_ptr(), (t.len() - 1) as i32, &mut sz);
        SelectObject(hdc, old);
        sz.cx
    }

    /// A rounded square with a project's initials.
    pub(super) unsafe fn draw_avatar(&self, hdc: HDC, r: RECT, name: &str, font: HFONT) {
        self.fill_round(hdc, r, (r.right - r.left) * 2 / 5, avatar_color(name), None);
        self.text(hdc, &initials(name), r, font, hex(0xffffff), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    }

    /// A pill with text, e.g. the new version in magenta. Returns its right edge.
    pub(super) unsafe fn draw_pill(&self, hdc: HDC, x: i32, top: i32, bottom: i32, text: &str, font: HFONT, bg: u32, fg: u32) -> i32 {
        let tw = self.text_w(hdc, text, font);
        let r = RECT { left: x, top, right: x + tw + self.s(14), bottom };
        self.fill_round(hdc, r, self.s(8), bg, None);
        self.text(hdc, text, r, font, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        r.right
    }

    /// A tag chip in the sidebar: a fully rounded pill, with a white outline when it is the one shown.
    unsafe fn chip(&self, hdc: HDC, r: RECT, fill: u32, outline: bool) {
        let radius = r.bottom - r.top;
        if outline {
            self.fill_round(hdc, r, radius, hex(0xffffff), None);
            let w = self.s(2);
            self.fill_round(hdc, RECT { left: r.left + w, top: r.top + w, right: r.right - w, bottom: r.bottom - w }, radius - 2 * w, fill, None);
        } else {
            self.fill_round(hdc, r, radius, fill, None);
        }
    }

    /// Is the list showing only `tag` (picked in the sidebar, or a tags-only search for just it)?
    pub(super) fn tag_shown(&self, tag: &str) -> bool {
        if self.filter_kind.borrow().strip_prefix("tag:").is_some_and(|t| t.eq_ignore_ascii_case(tag)) {
            return true;
        }
        self.tags_mode.get() && self.filter_query().trim().eq_ignore_ascii_case(tag)
    }

    /// Show only `tag` (None: every project again), from the sidebar.
    pub(super) fn show_tag(&self, tag: Option<&str>) {
        if self.tags_mode.get() && !self.filter_query().trim().is_empty() {
            self.clear_filter(); // a tags-only search for the tag would hide the rest
        }
        match tag {
            Some(t) => self.set_kind(&format!("tag:{}", t)),
            None => self.set_kind("all"),
        }
        self.refresh_side();
    }

    /// Right click on a tag in the sidebar: Show only, Color, Tag settings.
    pub(super) unsafe fn side_tag_menu(&self, tag: &str, x: i32, y: i32) {
        const C_SHOW: u32 = 1;
        const C_SETTINGS: u32 = 2;
        const C_COLOR: u32 = 100;
        let menu = CreatePopupMenu();
        let shown = tag.replace('&', "&&");
        let on = self.tag_shown(tag);
        AppendMenuW(menu, MF_STRING | if on { MF_CHECKED } else { 0 }, C_SHOW as usize, w(&format!("Show only \"{}\"", shown)).as_ptr());
        let (cm, swatches) = self.color_menu(tag, C_COLOR);
        AppendMenuW(menu, MF_POPUP, cm as usize, w("Color").as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, C_SETTINGS as usize, w("Tag settings...").as_ptr());
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, self.hwnd.get(), null()) as u32;
        DestroyMenu(menu);
        for b in swatches {
            DeleteObject(b as HGDIOBJ);
        }
        match cmd {
            C_SHOW => self.show_tag(if on { None } else { Some(tag) }),
            C_SETTINGS => {
                crate::dialogs::show_tag_settings(self, self.hwnd.get(), Some(tag));
                self.refresh_side();
            }
            c if (C_COLOR..=C_COLOR + COLOR_AUTO).contains(&c) => {
                self.color_command(tag, c - C_COLOR);
                self.refresh_side();
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ sidebar
    /// Lay the sidebar's rows out in `r`.
    pub(super) fn layout_side(&self, r: RECT) {
        self.side_rect.set(r);
        let mut items: Vec<(Side, RECT)> = Vec::new();
        let (pad, row) = (self.s(12), self.s(36));
        let (left, right) = (r.left + pad, r.right - pad);
        let mut y = r.top + self.s(52); // brand row above
        items.push((Side::NewReleases, RECT { left, top: y, right, bottom: y + self.s(40) }));
        y += self.s(40) + self.s(30); // "TABS" label
        let names: Vec<String> = std::iter::once(String::new()).chain(self.data.borrow().settings.tabs.iter().map(|t| t.name.clone())).collect();
        for n in names {
            items.push((Side::Tab(n), RECT { left, top: y, right, bottom: y + row }));
            y += row + self.s(2);
        }
        items.push((Side::NewTab, RECT { left, top: y, right, bottom: y + self.s(32) }));
        y += self.s(32);
        // the bottom block, from the bottom up: Theme, Settings, Export, Import, Sync stars
        let mut by = r.bottom - self.s(12);
        let mut bottom: Vec<(Side, RECT)> = Vec::new();
        for s in [Side::Theme, Side::Settings, Side::Export, Side::Import, Side::Stars] {
            bottom.push((s, RECT { left, top: by - self.s(32), right, bottom: by }));
            by -= self.s(32);
        }
        let info_top = by - self.s(44); // last check + API calls
        // tags in between, as chips that wrap (as many rows as fit)
        let tags_top = y + self.s(30);
        let chip_h = self.s(24);
        unsafe {
            let hdc = GetDC(self.hwnd.get());
            let f = self.fonts.get().ui;
            let mut tags = all_tags_with_updates(&self.data.borrow().projects);
            tags.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
            let (mut x, mut ty) = (left, tags_top);
            let untagged = self.data.borrow().projects.iter().filter(|p| p.tags.is_empty()).count();
            let mut chips: Vec<(Side, String)> = Vec::new();
            if untagged > 0 {
                chips.push((Side::Untagged, format!("No tags \u{b7} {}", untagged)));
            }
            chips.extend(tags.into_iter().map(|(tag, n, _)| {
                let label = format!("{} \u{b7} {}", tag, n);
                (Side::Tag(tag), label)
            }));
            for (side, label) in chips {
                let cw = (self.text_w(hdc, &label, f) + self.s(20)).min(right - left);
                if x + cw > right {
                    x = left;
                    ty += chip_h + self.s(6);
                }
                if ty + chip_h > info_top - self.s(8) {
                    break;
                }
                items.push((side, RECT { left: x, top: ty, right: x + cw, bottom: ty + chip_h }));
                x += cw + self.s(6);
            }
            ReleaseDC(self.hwnd.get(), hdc);
        }
        items.extend(bottom.into_iter().rev());
        *self.side_items.borrow_mut() = items;
        self.side_tags_top.set(if tags_top + chip_h <= info_top - self.s(8) { tags_top } else { 0 });
        self.side_info_top.set(info_top);
    }

    /// Lay out again and repaint (names, counts, the tab shown, tags changed).
    pub(super) fn refresh_side(&self) {
        let r = self.side_rect.get();
        if r.right <= r.left {
            return;
        }
        self.layout_side(r);
        unsafe {
            RedrawWindow(self.hwnd.get(), &r, null_mut(), RDW_INVALIDATE | RDW_ERASE);
        }
        self.refresh_header();
    }

    pub(super) fn side_at(&self, x: i32, y: i32) -> Option<(usize, Side)> {
        let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        self.side_items.borrow().iter().enumerate().find(|(_, (_, r))| inside(r)).map(|(i, (s, _))| (i, s.clone()))
    }

    /// The mouse moved over the window: hover highlight in the sidebar.
    pub(super) fn side_mouse(&self, x: i32, y: i32) {
        let hit = self.side_at(x, y).map_or(-1, |(i, _)| i as isize);
        let old = self.side_hover.get();
        if hit != old {
            self.side_hover.set(hit);
            unsafe {
                // repaint just the row the mouse left and the one it entered
                for i in [old, hit] {
                    if let Some((_, r)) = (i >= 0).then(|| self.side_items.borrow().get(i as usize).cloned()).flatten() {
                        RedrawWindow(self.hwnd.get(), &r, null_mut(), RDW_INVALIDATE | RDW_ERASE);
                    }
                }
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd.get(), dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
        }
    }

    pub(super) fn side_click(&self, s: Side) {
        match s {
            Side::NewReleases => {
                let on = !self.all_new.get();
                self.all_new.set(on);
                self.render();
                self.refresh_side();
                if on {
                    let n = self.data.borrow().projects.iter().filter(|p| has_update(p)).count();
                    self.set_status(&format!("New releases: {} in every tab. Click it again to go back to the tab.", plural(n, "project")));
                }
            }
            Side::Tab(name) => {
                let was_new = self.all_new.replace(false);
                if was_new && self.current_tab().eq_ignore_ascii_case(&name) {
                    self.render();
                    self.refresh_side();
                } else {
                    self.select_tab(&name);
                }
            }
            Side::NewTab => {
                if let Some(name) = self.new_tab() {
                    self.all_new.set(false);
                    self.select_tab(&name);
                }
            }
            Side::Tag(tag) => {
                let same = self.tag_shown(&tag);
                self.show_tag(if same { None } else { Some(&tag) });
            }
            Side::Untagged => {
                let same = *self.filter_kind.borrow() == "untagged";
                self.set_kind(if same { "all" } else { "untagged" });
                self.refresh_side();
            }
            Side::Stars => {
                if !self.busy.get() {
                    self.sync_stars();
                }
            }
            Side::Import => self.import_json(),
            Side::Export => self.export_json(),
            Side::Settings => dialogs::show_settings(self),
            Side::Theme => self.toggle_theme(),
        }
    }

    pub(super) unsafe fn draw_side(&self, hdc: HDC) {
        let r = self.side_rect.get();
        if r.right <= r.left {
            return;
        }
        let p = self.pal();
        let f = self.fonts.get();
        self.fill_rect(hdc, r, p.chrome);
        let pad = self.s(12);
        // brand: the icon and the name
        let icon = self.brand_icon.get();
        let isz = self.s(24);
        let by = r.top + self.s(14);
        if !icon.is_null() {
            DrawIconEx(hdc, r.left + pad + self.s(4), by, icon, isz, isz, 0, null_mut(), DI_NORMAL);
        }
        self.text(hdc, APP_NAME, RECT { left: r.left + pad + self.s(36), top: by, right: r.right - pad, bottom: by + isz }, f.name, p.chrome_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        let (stats, colors, total_new, cur_tab, kind) = {
            let d = self.data.borrow();
            (
                tab_stats(&d.projects, &d.settings.tabs),
                d.settings.tabs.iter().map(|t| t.color).collect::<Vec<usize>>(),
                d.projects.iter().filter(|p| has_update(p)).count(),
                d.settings.tab.clone(),
                self.filter_kind.borrow().clone(),
            )
        };
        let hover = self.side_hover.get();
        let busy = self.busy.get();
        let e = self.s(8);
        let items = self.side_items.borrow();
        let label = |text: &str, y: i32| {
            self.text(hdc, text, RECT { left: r.left + pad + self.s(10), top: y, right: r.right - pad, bottom: y + self.s(20) }, f.small, p.chrome_muted, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        };
        let mut tab_i = 0usize;
        for (i, (s, ir)) in items.iter().enumerate() {
            let hot = hover == i as isize;
            let ir = *ir;
            match s {
                Side::NewReleases => {
                    let on = self.all_new.get();
                    let fill = if on || hot { p.accent } else { mix(p.accent, p.chrome, 0.12) };
                    self.fill_round(hdc, ir, e, fill, if on { Some(p.chrome_fg) } else { None });
                    let g = [G_DOWNLOAD, 0];
                    let gr = RECT { left: ir.left + self.s(12), top: ir.top, right: ir.left + self.s(32), bottom: ir.bottom };
                    self.text(hdc, &String::from_utf16_lossy(&g[..1]), gr, f.icon, p.accent_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    self.text(hdc, "New releases", RECT { left: ir.left + self.s(38), top: ir.top, right: ir.right - self.s(40), bottom: ir.bottom }, f.bold, p.accent_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    if total_new > 0 {
                        let t = total_new.to_string();
                        let tw = self.text_w(hdc, &t, f.bold) + self.s(14);
                        let pr = RECT { left: ir.right - self.s(10) - tw, top: ir.top + self.s(10), right: ir.right - self.s(10), bottom: ir.bottom - self.s(10) };
                        self.fill_round(hdc, pr, pr.bottom - pr.top, p.chrome, None);
                        self.text(hdc, &t, pr, f.bold, p.chrome_fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                    }
                    label("TABS", ir.bottom + self.s(8));
                }
                Side::Tab(name) => {
                    let shown = !self.all_new.get() && name.eq_ignore_ascii_case(&cur_tab);
                    if shown || hot {
                        self.fill_round(hdc, ir, e, if shown { p.chrome_sel } else { mix(p.chrome_sel, p.chrome, 0.5) }, None);
                    }
                    let dot = if name.is_empty() { hex(0xc9d6db) } else { hex(tab_rgb(colors.get(tab_i.saturating_sub(1)).copied().unwrap_or(0))) };
                    let ds = self.s(10);
                    let dy = (ir.top + ir.bottom - ds) / 2;
                    self.fill_round(hdc, RECT { left: ir.left + self.s(12), top: dy, right: ir.left + self.s(12) + ds, bottom: dy + ds }, self.s(4), dot, None);
                    let (_, up) = stats.get(tab_i).copied().unwrap_or((0, 0));
                    let mut right = ir.right - self.s(10);
                    if up > 0 {
                        let t = format!("{} new", up);
                        let tw = self.text(hdc, &t, RECT { left: ir.left, top: ir.top, right, bottom: ir.bottom }, f.ui, p.accent, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
                        right -= tw + self.s(8);
                    }
                    let n = if name.is_empty() { MAIN_TAB } else { name.as_str() };
                    self.text(hdc, n, RECT { left: ir.left + self.s(32), top: ir.top, right, bottom: ir.bottom }, if shown { f.bold } else { f.ui }, p.chrome_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                    tab_i += 1;
                }
                Side::NewTab => {
                    let col = if hot { p.chrome_fg } else { p.chrome_muted };
                    self.text(hdc, "+   New tab", RECT { left: ir.left + self.s(12), top: ir.top, right: ir.right, bottom: ir.bottom }, f.ui, col, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    if self.side_tags_top.get() > 0 {
                        label("TAGS", self.side_tags_top.get() - self.s(26));
                    }
                }
                Side::Tag(tag) => {
                    // the tag's own colour (as its pills in the list); the one shown gets a white outline
                    let on = self.tag_shown(tag);
                    let (bg, fg) = tag_chip_colors(self.dark.get(), self.tag_slot(tag));
                    let fill = if hot && !on { mix(bg, hex(0xffffff), 0.25) } else { bg };
                    self.chip(hdc, ir, fill, on);
                    let n = all_tags_count(&self.data.borrow().projects, tag);
                    let t = format!("{} \u{b7} {}", tag, n);
                    self.text(hdc, &t, RECT { left: ir.left + self.s(8), top: ir.top, right: ir.right - self.s(8), bottom: ir.bottom }, f.ui, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
                Side::Untagged => {
                    let on = kind == "untagged";
                    let fill = if hot && !on { p.chrome_sel } else { p.chrome_chip };
                    self.chip(hdc, ir, fill, on);
                    let n = self.data.borrow().projects.iter().filter(|p| p.tags.is_empty()).count();
                    let t = format!("No tags \u{b7} {}", n);
                    self.text(hdc, &t, RECT { left: ir.left + self.s(8), top: ir.top, right: ir.right - self.s(8), bottom: ir.bottom }, f.ui, p.chrome_fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
                }
                other => {
                    if hot {
                        self.fill_round(hdc, ir, e, mix(p.chrome_sel, p.chrome, 0.5), None);
                    }
                    let (glyph, text) = match other {
                        Side::Stars => (G_STAR, "Sync stars"),
                        Side::Import => (G_IMPORT, "Import"),
                        Side::Export => (G_EXPORT, "Export"),
                        Side::Settings => (G_GEAR, "Settings"),
                        _ => {
                            if self.dark.get() {
                                (G_SUN, "Light mode")
                            } else {
                                (G_MOON, "Dark mode")
                            }
                        }
                    };
                    let col = if busy && *other == Side::Stars { p.chrome_muted } else { mix(p.chrome_fg, p.chrome, 0.08) };
                    let g = String::from_utf16_lossy(&[glyph]);
                    self.text(hdc, &g, RECT { left: ir.left + self.s(12), top: ir.top, right: ir.left + self.s(32), bottom: ir.bottom }, f.icon, col, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    self.text(hdc, text, RECT { left: ir.left + self.s(38), top: ir.top, right: ir.right, bottom: ir.bottom }, f.ui, col, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                }
            }
        }
        // last check and the API calls left, above the bottom rows
        let it = self.side_info_top.get();
        let last = self.data.borrow().settings.last_sync.clone();
        let mut info = if last.is_empty() { "Not checked yet".to_string() } else { last_sync_label(&last).replace("Last sync", "Last check") };
        if let Some(n) = self.net.rate_remaining() {
            info.push_str(&format!("\n{} API calls left", n));
        }
        self.text(hdc, &info, RECT { left: r.left + pad + self.s(10), top: it, right: r.right - pad, bottom: it + self.s(40) }, f.ui, p.chrome_muted, DT_LEFT | DT_WORDBREAK);
    }

    // ------------------------------------------------------------------ header
    pub(super) fn refresh_header(&self) {
        let r = self.head_rect.get();
        if r.right > r.left {
            unsafe { RedrawWindow(self.hwnd.get(), &r, null_mut(), RDW_INVALIDATE | RDW_ERASE) };
        }
    }

    /// (title, subtitle) above the list.
    pub(super) fn header_texts(&self) -> (String, String) {
        let d = self.data.borrow();
        if self.all_new.get() {
            let n = d.projects.iter().filter(|p| has_update(p)).count();
            return ("New releases".to_string(), format!("{} with a new release, in every tab", plural(n, "project")));
        }
        let kind = self.filter_kind.borrow().clone();
        let by_tag = kind.strip_prefix("tag:").map(|t| t.to_string()).or_else(|| (kind == "untagged").then(String::new));
        if let Some(t) = by_tag {
            let mine: Vec<&Project> = d.projects.iter().filter(|p| if t.is_empty() { p.tags.is_empty() } else { p.tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) }).collect();
            let up = mine.iter().filter(|p| has_update(p)).count();
            let title = if t.is_empty() { "No tags".to_string() } else { format!("Tag: {}", t) };
            return (title, format!("{} in every tab \u{b7} {} with a new release", plural(mine.len(), "project"), up));
        }
        let tab = &d.settings.tab;
        let mine: Vec<&Project> = d.projects.iter().filter(|p| in_tab(p, tab)).collect();
        let up = mine.iter().filter(|p| has_update(p)).count();
        let title = if tab.is_empty() { MAIN_TAB.to_string() } else { tab.clone() };
        let sub = if up > 0 { format!("{} \u{b7} {} with a new release", plural(mine.len(), "project"), up) } else { format!("{} \u{b7} all up to date", plural(mine.len(), "project")) };
        (title, if mine.is_empty() { "No projects yet: add one with the box on the right".to_string() } else { sub })
    }

    pub(super) unsafe fn draw_header(&self, hdc: HDC) {
        let r = self.head_rect.get();
        if r.right <= r.left {
            return;
        }
        let (p, f) = (self.pal(), self.fonts.get());
        let (title, sub) = self.header_texts();
        let th = self.s(30);
        self.text(hdc, &title, RECT { left: r.left, top: r.top, right: r.right, bottom: r.top + th }, f.title, p.fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        self.text(hdc, &sub, RECT { left: r.left, top: r.top + th, right: r.right, bottom: r.bottom }, f.ui, p.sub_fg, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_END_ELLIPSIS);
    }

    // ------------------------------------------------------------------ details panel
    /// The project the panel shows: the focused row if it is selected, else the first selected one.
    pub(super) fn panel_project(&self) -> Option<Project> {
        let keys = self.selected_keys();
        if keys.is_empty() {
            return None;
        }
        let focus = self.focused_key().filter(|k| keys.contains(k)).unwrap_or_else(|| keys[0].clone());
        self.data.borrow().projects.iter().find(|p| project_key(p) == focus).cloned()
    }

    /// Where the panel's controls go: (buttons row top, notes box rect, bottom buttons top).
    pub(super) fn panel_geometry(&self) -> (i32, RECT, i32) {
        let r = self.panel_rect.get();
        let pad = self.s(18);
        let buttons_top = r.top + self.s(170);
        let bottom_top = r.bottom - pad - self.s(30);
        let notes = RECT { left: r.left + pad, top: buttons_top + self.s(30) + self.s(44), right: r.right - pad, bottom: bottom_top - self.s(64) };
        (buttons_top, notes, bottom_top)
    }

    /// Selection changed (or the project did): show it in the panel.
    pub(super) fn refresh_panel(&self) {
        if !self.panel_on.get() {
            return;
        }
        let pr = self.panel_project();
        let count = self.selected_keys().len();
        unsafe {
            let hwnd = self.hwnd.get();
            let has = pr.is_some();
            let update = pr.as_ref().is_some_and(has_update);
            for id in [ID_SEEN, ID_OPEN, ID_REPO, ID_EDITTAGS, ID_REMOVE] {
                let h = GetDlgItem(hwnd, id);
                ShowWindow(h, if has { SW_SHOWNA } else { SW_HIDE });
                InvalidateRect(h, null(), 0);
            }
            EnableWindow(GetDlgItem(hwnd, ID_SEEN), (update || count > 1) as i32);
            EnableWindow(GetDlgItem(hwnd, ID_OPEN), pr.as_ref().is_some_and(|p| p.latest.is_some()) as i32);
            // the notes: cached, or loaded now (with a token), or on request
            let notes_edit = self.notes_edit.get();
            let load_btn = GetDlgItem(hwnd, ID_PNOTES);
            let mut text = String::new();
            let mut show_load = false;
            if let Some(p) = pr.as_ref().filter(|_| count == 1) {
                match &p.latest {
                    None => text = "No releases yet.".to_string(),
                    Some(l) => {
                        let cached = self.notes_cache.borrow().get(&project_key(p)).filter(|(id, _)| *id == format!("{:?}", l.id)).map(|(_, t)| t.clone());
                        match cached {
                            Some(t) => text = t,
                            None if *self.notes_loading.borrow() == project_key(p) => text = "Reading the release notes ...".to_string(),
                            None if !self.token().is_empty() => {
                                text = "Reading the release notes ...".to_string();
                                self.load_panel_notes(p);
                            }
                            None => show_load = true,
                        }
                    }
                }
            } else if count > 1 {
                text = format!("{} selected. Mark as seen and Remove act on all of them.", plural(count, "project"));
            }
            SetWindowTextW(notes_edit, w(&text.replace("\r\n", "\n").replace('\n', "\r\n")).as_ptr());
            ShowWindow(notes_edit, if has && !show_load { SW_SHOWNA } else { SW_HIDE });
            ShowWindow(load_btn, if has && show_load { SW_SHOWNA } else { SW_HIDE });
            let r = self.panel_rect.get();
            RedrawWindow(hwnd, &r, null_mut(), RDW_INVALIDATE | RDW_ERASE);
        }
    }

    /// Read the notes of `p`'s release in the background (shown in the panel when they arrive).
    pub(super) fn load_panel_notes(&self, p: &Project) {
        let key = project_key(p);
        if *self.notes_loading.borrow() == key {
            return;
        }
        *self.notes_loading.borrow_mut() = key.clone();
        let (net, token, target, p) = (self.net.clone(), self.token(), self.hwnd.get() as usize, p.clone());
        std::thread::spawn(move || {
            let id = p.latest.as_ref().map(|l| format!("{:?}", l.id)).unwrap_or_default();
            let result = fetch_release_notes(&*net, &p, &token).map_err(|e| e.to_string());
            post_job(target, Job::PanelNotes { key, id, result });
        });
    }

    /// The notes for the panel arrived.
    pub(super) fn panel_notes_done(&self, key: String, id: String, result: Result<ReleaseNotes, String>) {
        if *self.notes_loading.borrow() == key {
            self.notes_loading.borrow_mut().clear();
        }
        let text = match result {
            Ok(n) => {
                let mut t = String::new();
                if !n.title.is_empty() && n.title != n.tag {
                    t.push_str(&n.title);
                    t.push_str("\n\n");
                }
                t.push_str(if n.text.trim().is_empty() { "This release has no notes." } else { n.text.trim() });
                if !n.assets.is_empty() {
                    t.push_str(&format!("\n\nDownloads: {}", n.assets.len()));
                }
                t
            }
            Err(e) => format!("Could not read the release notes: {}", e),
        };
        self.notes_cache.borrow_mut().insert(key, (id, text));
        self.refresh_panel();
    }

    pub(super) unsafe fn draw_panel(&self, hdc: HDC) {
        let r = self.panel_rect.get();
        if !self.panel_on.get() || r.right <= r.left {
            return;
        }
        let (p, f) = (self.pal(), self.fonts.get());
        self.fill_round(hdc, r, self.s(14), p.field, Some(p.line));
        let pad = self.s(18);
        let (left, right) = (r.left + pad, r.right - pad);
        let Some(pr) = self.panel_project() else {
            let mid = (r.top + r.bottom) / 2;
            self.text(hdc, "No project selected", RECT { left, top: mid - self.s(30), right, bottom: mid - self.s(6) }, f.name, p.fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            self.text(hdc, "Select one to see its release, notes and actions here.", RECT { left, top: mid, right, bottom: mid + self.s(40) }, f.ui, p.sub_fg, DT_CENTER | DT_WORDBREAK);
            return;
        };
        let name = display_name(&pr);
        let mut y = r.top + pad;
        let av = self.s(44);
        self.draw_avatar(hdc, RECT { left, top: y, right: left + av, bottom: y + av }, &name, f.bold);
        let tx = left + av + self.s(12);
        self.text(hdc, &name, RECT { left: tx, top: y, right, bottom: y + self.s(24) }, f.name, p.fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        let sub = format!("{} \u{b7} {} \u{b7} in {}", repo_path(&pr), source_label(&pr), tab_name_of(&pr));
        self.text(hdc, &sub, RECT { left: tx, top: y + self.s(24), right, bottom: y + av }, f.ui, p.sub_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        y += av + self.s(10);
        let desc = match &pr.error {
            Some(e) => e.clone(),
            None if pr.description.is_empty() => NO_DESCRIPTION.to_string(),
            None => pr.description.clone(),
        };
        let col = if pr.error.is_some() { p.error_fg } else { mix(p.fg, p.field, 0.2) };
        self.text(hdc, &desc, RECT { left, top: y, right, bottom: y + self.s(52) }, f.ui, col, DT_LEFT | DT_WORDBREAK | DT_END_ELLIPSIS | DT_EDITCONTROL);
        // the release line, just above the buttons
        let (bt, notes, bottom_top) = self.panel_geometry();
        let ry = bt - self.s(38);
        self.fill_rect(hdc, RECT { left: r.left + 1, top: ry - self.s(10), right: r.right - 1, bottom: ry - self.s(9) }, p.line);
        let rb = RECT { left, top: ry, right, bottom: ry + self.s(26) };
        match &pr.latest {
            Some(l) if has_update(&pr) => {
                let w1 = self.text(hdc, "New release", rb, f.bold, p.fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                let mut x = left + w1 + self.s(10);
                if let Some(old) = seen_tag(&pr) {
                    let w2 = self.text(hdc, &old, RECT { left: x, ..rb }, f.ui, p.sub_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    x += w2 + self.s(6);
                    let w3 = self.text(hdc, "\u{2192}", RECT { left: x, ..rb }, f.ui, p.badge, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                    x += w3 + self.s(6);
                }
                self.draw_pill(hdc, x, rb.top + self.s(2), rb.bottom - self.s(2), &l.tag, f.bold, p.badge, p.badge_fg);
                self.text(hdc, &published_label(&pr), rb, f.ui, p.sub_fg, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            }
            Some(l) => {
                let w1 = self.text(hdc, &l.tag, rb, f.bold, p.fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                self.text(hdc, "\u{b7} up to date", RECT { left: left + w1 + self.s(6), ..rb }, f.ui, p.sub_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                self.text(hdc, &published_label(&pr), rb, f.ui, p.sub_fg, DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
            }
            None => {
                self.text(hdc, "No releases yet", rb, f.ui, p.none_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            }
        }
        // "RELEASE NOTES" label and a line under the buttons
        self.fill_rect(hdc, RECT { left: r.left + 1, top: bt + self.s(42), right: r.right - 1, bottom: bt + self.s(43) }, p.line);
        self.text(hdc, "RELEASE NOTES", RECT { left, top: notes.top - self.s(24), right, bottom: notes.top - self.s(4) }, f.small, p.sub_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        // tags, checked, favorite
        let my = notes.bottom + self.s(10);
        self.fill_rect(hdc, RECT { left: r.left + 1, top: my - self.s(4), right: r.right - 1, bottom: my - self.s(3) }, p.line);
        let lw = self.s(76);
        let rowr = |i: i32| RECT { left, top: my + i * self.s(18), right, bottom: my + (i + 1) * self.s(18) };
        let tags = if pr.tags.is_empty() { "-".to_string() } else { pr.tags.join(", ") };
        for (i, (k, v)) in [("TAGS", tags), ("CHECKED", checked_label(&pr)), ("FAVORITE", if pr.favorite { "\u{2605} Yes".to_string() } else { "No".to_string() })].iter().enumerate() {
            let rr = rowr(i as i32);
            self.text(hdc, k, rr, f.small, p.sub_fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
            self.text(hdc, v, RECT { left: left + lw, ..rr }, f.ui, p.fg, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        }
        let _ = bottom_top;
    }
}

/// How many projects carry `tag` (any case).
fn all_tags_count(projects: &[Project], tag: &str) -> usize {
    projects.iter().filter(|p| p.tags.iter().any(|t| t.eq_ignore_ascii_case(tag))).count()
}

/// The release the user last saw, if it is known and not the current one.
fn seen_tag(p: &Project) -> Option<String> {
    let s = p.seen_tag.as_ref()?;
    if s.is_empty() || Some(s) == p.latest.as_ref().map(|l| &l.tag) {
        return None;
    }
    Some(s.clone())
}

/// Blend two COLORREFs: `t` = 0 gives `a`, 1 gives `b`.
pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |c: u32, s: u32| ((c >> s) & 0xff) as f32;
    let m = |s: u32| ((ch(a, s) + (ch(b, s) - ch(a, s)) * t).round() as u32) << s;
    m(0) | m(8) | m(16)
}
