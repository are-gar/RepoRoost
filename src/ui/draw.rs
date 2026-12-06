//! Drawing: the owner-drawn buttons, the list rows, the header and the progress bar.

use super::*;

impl App {
    /// The progress bar: a rounded track with the done part (or, while busy, a moving segment)
    /// in the accent colour. Painted on the window background (see WM_ERASEBKGND).
    pub(super) unsafe fn draw_progress(&self, hdc: HDC) {
        let r = self.progress_rect.get();
        let width = r.right - r.left;
        if width <= 0 || self.progress.get() == Prog::Off {
            return;
        }
        let p = self.pal();
        let e = r.bottom - r.top; // fully rounded ends
        let pill = |left: i32, right: i32, color: u32| {
            if right <= left {
                return;
            }
            let br = CreateSolidBrush(color);
            let pen = CreatePen(PS_SOLID, 1, color);
            let (ob, op) = (SelectObject(hdc, br as HGDIOBJ), SelectObject(hdc, pen as HGDIOBJ));
            RoundRect(hdc, left, r.top, right, r.bottom, e, e);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(br as HGDIOBJ);
            DeleteObject(pen as HGDIOBJ);
        };
        pill(r.left, r.right, p.line);
        match self.progress.get() {
            Prog::Part(done, total) => {
                let fill = if total == 0 { width } else { (width as i64 * done.min(total) as i64 / total as i64) as i32 };
                if fill > 0 {
                    pill(r.left, r.left + fill.max(e), p.accent);
                }
            }
            Prog::Busy => {
                // a segment a third of the track wide sweeping left to right, about once a second
                let seg = (width / 3).max(e);
                let span = width + seg;
                let x = (self.anim.get() as i64 * span as i64 / 40 % span as i64) as i32 - seg;
                pill((r.left + x).max(r.left), (r.left + x + seg).min(r.right), p.accent);
            }
            Prog::Off => {}
        }
    }

    pub(super) unsafe fn draw_button(&self, dis: &DRAWITEMSTRUCT) {
        let p = self.pal();
        let id = dis.CtlID as i32;
        if id == ID_PENCIL {
            let (bg, fg) = self.row_colors(self.pencil_row.get());
            let br = CreateSolidBrush(bg);
            FillRect(dis.hDC, &dis.rcItem, br);
            DeleteObject(br as HGDIOBJ);
            SetBkMode(dis.hDC, TRANSPARENT as i32);
            SetTextColor(dis.hDC, fg);
            let old = SelectObject(dis.hDC, self.fonts.get().icon as HGDIOBJ);
            let g = [G_EDIT, 0u16];
            let mut r = dis.rcItem;
            DrawTextW(dis.hDC, g.as_ptr(), 1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(dis.hDC, old);
            return;
        }
        let (_, glyph, text) = match BUTTONS.iter().find(|b| b.0 == id) {
            Some(b) => *b,
            None => return,
        };
        let kind_text;
        let text: &str = if id == ID_FKIND {
            kind_text = format!("Show: {}", filter_kind_text(&self.filter_kind.borrow()));
            &kind_text
        } else if id == ID_FMODE {
            if self.tags_mode.get() { "Search: Tags" } else { "Search: All" }
        } else {
            text
        };
        let glyph = if id == ID_THEME {
            if self.dark.get() { G_SUN } else { G_MOON }
        } else if id == ID_FMODE && self.tags_mode.get() {
            G_TAG
        } else {
            glyph
        };
        let disabled = dis.itemState & ODS_DISABLED != 0;
        let pressed = dis.itemState & ODS_SELECTED != 0;
        let hdc = dis.hDC;
        let rc = dis.rcItem;
        let flat = id == ID_THEME; // icon only, no box
        let red = id == ID_STOP && !disabled && (self.stop_hot.get() || pressed);
        // filled buttons: Check for updates, and Mark as seen while there is something to mark
        let primary = !disabled && (id == ID_CHECK || id == ID_SEEN);
        // the buttons in the details panel sit on the panel's colour
        let on_panel = [ID_SEEN, ID_OPEN, ID_REPO, ID_EDITTAGS, ID_REMOVE, ID_PNOTES].contains(&id);
        // corners first get the background behind the button, then the rounded box (Windows 11 look)
        let back = CreateSolidBrush(if on_panel { p.field } else { p.bg });
        FillRect(hdc, &rc, back);
        DeleteObject(back as HGDIOBJ);
        if flat {
            if pressed {
                let fill = CreateSolidBrush(p.btn_active);
                let (ob, op) = (SelectObject(hdc, fill as HGDIOBJ), SelectObject(hdc, GetStockObject(NULL_PEN)));
                let e = self.s(8);
                RoundRect(hdc, rc.left, rc.top, rc.right + 1, rc.bottom + 1, e, e);
                SelectObject(hdc, ob);
                SelectObject(hdc, op);
                DeleteObject(fill as HGDIOBJ);
            }
        } else if red {
            // Stop under the mouse: red, like a window's close button (darker while pressed)
            let color = hex(if pressed { 0x9f2016 } else { 0xc42b1c });
            let fill = CreateSolidBrush(color);
            let pen = CreatePen(PS_SOLID, 1, color);
            let (ob, op) = (SelectObject(hdc, fill as HGDIOBJ), SelectObject(hdc, pen as HGDIOBJ));
            let e = self.s(8);
            RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, e, e);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(fill as HGDIOBJ);
            DeleteObject(pen as HGDIOBJ);
        } else if primary {
            let color = if pressed { side::mix(p.primary, 0, 0.2) } else { p.primary };
            let pen_c = if dis.itemState & ODS_FOCUS != 0 { p.accent } else { color };
            self.fill_round(hdc, rc, self.s(8), color, Some(pen_c));
        } else {
            let fill = CreateSolidBrush(if pressed { p.btn_active } else { p.btn_bg });
            let pen = CreatePen(PS_SOLID, 1, if dis.itemState & ODS_FOCUS != 0 { p.sel_line } else { p.border });
            let (ob, op) = (SelectObject(hdc, fill as HGDIOBJ), SelectObject(hdc, pen as HGDIOBJ));
            let e = self.s(8);
            RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, e, e);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(fill as HGDIOBJ);
            DeleteObject(pen as HGDIOBJ);
        }
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, if disabled { p.none_fg } else if red { hex(0xffffff) } else if primary { p.primary_fg } else if id == ID_REMOVE { p.error_fg } else { p.fg });
        let f = self.fonts.get();
        let old = SelectObject(hdc, f.ui as HGDIOBJ);
        let tw = if text.is_empty() { 0 } else { self.text_width(hdc, text) };
        // a narrow button (the details panel's) drops its icon rather than cut its text
        let room = (rc.right - rc.left) - self.s(16);
        let with_icon = text.is_empty() || tw + self.s(22) <= room;
        let icon_w = if with_icon { self.s(16) } else { 0 };
        let gap = if text.is_empty() || !with_icon { 0 } else { self.s(6) };
        let total = icon_w + gap + tw;
        let x0 = rc.left + ((rc.right - rc.left) - total) / 2;
        let mut ir = RECT { left: x0, top: rc.top, right: x0 + icon_w, bottom: rc.bottom };
        if with_icon {
            SelectObject(hdc, f.icon as HGDIOBJ);
            let g = [glyph, 0u16];
            DrawTextW(hdc, g.as_ptr(), 1, &mut ir, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        if !text.is_empty() {
            SelectObject(hdc, f.ui as HGDIOBJ);
            let mut tr = RECT { left: x0 + icon_w + gap, top: rc.top, right: rc.right, bottom: rc.bottom };
            let t = w(text);
            DrawTextW(hdc, t.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        SelectObject(hdc, old);
    }

    /// (background, text) colours of a list row, selection included.
    pub(super) fn row_colors(&self, row: isize) -> (u32, u32) {
        let p = self.pal();
        let c = self.ctl.get();
        if row < 0 {
            return (p.field, p.fg);
        }
        unsafe {
            if SendMessageW(c.list, LVM_GETITEMSTATE, row as usize, LVIS_SELECTED as isize) as u32 & LVIS_SELECTED != 0 {
                return (p.sel_bg, p.sel_fg);
            }
        }
        let (data, view) = (self.data.borrow(), self.view.borrow());
        match view.get(row as usize).and_then(|&i| data.projects.get(i)) {
            Some(pr) if pr.error.is_some() => (p.field, p.error_fg),
            Some(pr) if has_update(pr) => (p.update_bg, p.update_fg),
            Some(pr) if pr.latest.is_none() => (p.field, p.none_fg),
            _ => (p.field, p.fg),
        }
    }

    /// One header cell, drawn by us so dark and light mode get the right colours.
    pub(super) unsafe fn header_item(&self, hdc: HDC, rc: RECT, i: usize, hot: bool) {
        let p = self.pal();
        let c = self.ctl.get();
        let br = CreateSolidBrush(if hot { p.btn_bg } else { p.head_bg });
        FillRect(hdc, &rc, br);
        DeleteObject(br as HGDIOBJ);
        let ln = CreateSolidBrush(p.line);
        FillRect(hdc, &RECT { left: rc.right - 1, top: rc.top + 2, right: rc.right, bottom: rc.bottom - 2 }, ln);
        FillRect(hdc, &RECT { left: rc.left, top: rc.bottom - 1, right: rc.right, bottom: rc.bottom }, ln);
        DeleteObject(ln as HGDIOBJ);
        let mut buf = [0u16; 64];
        let mut item: HDITEMW = std::mem::zeroed();
        item.mask = HDI_TEXT;
        item.pszText = buf.as_mut_ptr();
        item.cchTextMax = 63;
        SendMessageW(c.header, HDM_GETITEMW, i, &mut item as *mut HDITEMW as isize);
        let sorted = COLS.get(i).map_or(false, |col| *self.sort_col.borrow() == col.0);
        let old = SelectObject(hdc, self.fonts.get().bold as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, p.fg);
        let mut tr = RECT { left: rc.left + self.s(6), top: rc.top, right: rc.right - self.s(if sorted { 20 } else { 6 }), bottom: rc.bottom };
        DrawTextW(hdc, buf.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(hdc, old);
        if sorted {
            let (cx, cy, h) = (rc.right - self.s(12), (rc.top + rc.bottom) / 2, self.s(3));
            let pts = if self.sort_asc.get() {
                [POINT { x: cx - h - 1, y: cy + h / 2 + 1 }, POINT { x: cx + h + 1, y: cy + h / 2 + 1 }, POINT { x: cx, y: cy - h }]
            } else {
                [POINT { x: cx - h - 1, y: cy - h / 2 - 1 }, POINT { x: cx + h + 1, y: cy - h / 2 - 1 }, POINT { x: cx, y: cy + h }]
            };
            let ab = CreateSolidBrush(p.fg);
            let ap = CreatePen(PS_SOLID, 1, p.fg);
            let (ob, op) = (SelectObject(hdc, ab as HGDIOBJ), SelectObject(hdc, ap as HGDIOBJ));
            Polygon(hdc, pts.as_ptr(), 3);
            SelectObject(hdc, ob);
            SelectObject(hdc, op);
            DeleteObject(ab as HGDIOBJ);
            DeleteObject(ap as HGDIOBJ);
        }
    }

    /// WM_PAINT of the header (called from its subclass): the whole header is painted here, so the
    /// system never draws its own white/black version.
    pub(super) unsafe fn header_paint(&self, hwnd: HWND) {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut cr);
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, cr.right.max(1), cr.bottom.max(1));
        let old_bmp = SelectObject(mem, bmp as HGDIOBJ);
        let bg = CreateSolidBrush(self.pal().head_bg);
        FillRect(mem, &cr, bg);
        DeleteObject(bg as HGDIOBJ);
        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        ScreenToClient(hwnd, &mut pt);
        let mut hti: HDHITTESTINFO = std::mem::zeroed();
        hti.pt = pt;
        let hot = SendMessageW(hwnd, HDM_HITTEST, 0, &mut hti as *mut HDHITTESTINFO as isize);
        let hot = if hti.flags & HHT_ONHEADER != 0 { hot } else { -1 };
        let n = SendMessageW(hwnd, HDM_GETITEMCOUNT, 0, 0).max(0) as usize;
        for i in 0..n {
            let mut r: RECT = std::mem::zeroed();
            if SendMessageW(hwnd, HDM_GETITEMRECT, i, &mut r as *mut RECT as isize) != 0 {
                self.header_item(mem, r, i, hot == i as isize);
            }
        }
        BitBlt(hdc, 0, 0, cr.right, cr.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old_bmp);
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem);
        EndPaint(hwnd, &ps);
    }

    pub(super) unsafe fn custom_draw(&self, cd: *mut NMLVCUSTOMDRAW) -> isize {
        let cd = &mut *cd;
        let p = self.pal();
        let c = self.ctl.get();
        match cd.nmcd.dwDrawStage {
            CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize,
            CDDS_ITEMPREPAINT => {
                // Each row is drawn completely here (background, selection, text), so the colours
                // are exactly ours, the selection turns blue at once and no theme animation or
                // pale theme colour can get in the way.
                let row = cd.nmcd.dwItemSpec;
                let (bg, fg) = self.row_colors(row as isize);
                let hdc = cd.nmcd.hdc;
                let mut ir: RECT = std::mem::zeroed();
                ir.left = LVIR_BOUNDS as i32;
                if SendMessageW(c.list, LVM_GETITEMRECT, row, &mut ir as *mut RECT as isize) == 0 {
                    return CDRF_DODEFAULT as isize;
                }
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(c.list, &mut cr);
                let br = CreateSolidBrush(bg);
                FillRect(hdc, &RECT { left: 0, top: ir.top, right: cr.right, bottom: ir.bottom }, br);
                DeleteObject(br as HGDIOBJ);
                let selected = SendMessageW(c.list, LVM_GETITEMSTATE, row, LVIS_SELECTED as isize) as u32 & LVIS_SELECTED != 0;
                let (name, update, new_tag) = {
                    let (data, view) = (self.data.borrow(), self.view.borrow());
                    match view.get(row).and_then(|&i| data.projects.get(i)) {
                        Some(pr) => (display_name(pr), has_update(pr), pr.latest.as_ref().map(|l| l.tag.clone()).unwrap_or_default()),
                        None => (String::new(), false, String::new()),
                    }
                };
                // a marigold stripe on the left edge of every row with an update
                if update {
                    self.fill_rect(hdc, RECT { left: 0, top: ir.top, right: self.s(4), bottom: ir.bottom }, p.accent);
                }
                let old = SelectObject(hdc, self.fonts.get().ui as HGDIOBJ);
                SetBkMode(hdc, TRANSPARENT as i32);
                SetTextColor(hdc, fg);
                let pad = self.s(8);
                let mut x = -GetScrollPos(c.list, SB_HORZ);
                for col in 0..COLS.len() {
                    let wd = SendMessageW(c.list, LVM_GETCOLUMNWIDTH, col, 0) as i32;
                    if x + wd > 0 && x < cr.right && COLS[col].0 == "tags" {
                        self.draw_tag_chips(hdc, RECT { left: x + pad, top: ir.top, right: x + wd - pad, bottom: ir.bottom - 1 }, row, fg, bg, selected);
                    } else if x + wd > 0 && x < cr.right && col == 0 {
                        // the project: avatar with its initials, then the name
                        let av = self.s(22);
                        let ay = ir.top + ((ir.bottom - ir.top) - av) / 2;
                        let ax = x + pad + if update { self.s(2) } else { 0 };
                        self.draw_avatar(hdc, RECT { left: ax, top: ay, right: ax + av, bottom: ay + av }, &name, self.fonts.get().small);
                        let t = w(&self.cell_text(row, col));
                        SelectObject(hdc, self.fonts.get().ui as HGDIOBJ);
                        SetTextColor(hdc, fg);
                        let mut tr = RECT { left: ax + av + self.s(8), top: ir.top, right: x + wd - pad, bottom: ir.bottom };
                        DrawTextW(hdc, t.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                    } else if x + wd > 0 && x < cr.right && COLS[col].0 == "release" && update && !new_tag.is_empty() {
                        // the new version as a magenta badge
                        let ph = self.s(20);
                        let py = ir.top + ((ir.bottom - ir.top) - ph) / 2;
                        let sv = SaveDC(hdc);
                        IntersectClipRect(hdc, x + pad, ir.top, x + wd - pad, ir.bottom);
                        self.draw_pill(hdc, x + pad, py, py + ph, &new_tag, self.fonts.get().bold, p.badge, p.badge_fg);
                        RestoreDC(hdc, sv);
                        SelectObject(hdc, self.fonts.get().ui as HGDIOBJ);
                        SetTextColor(hdc, fg);
                    } else if x + wd > 0 && x < cr.right {
                        let t = w(&self.cell_text(row, col));
                        let mut tr = RECT { left: x + pad, top: ir.top, right: x + wd - pad, bottom: ir.bottom };
                        DrawTextW(hdc, t.as_ptr(), -1, &mut tr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
                    }
                    x += wd;
                }
                SelectObject(hdc, old);
                // the selected row: an outline in navy (marigold in dark mode)
                if selected {
                    let b = CreateSolidBrush(p.sel_line);
                    let mut r = RECT { left: 0, top: ir.top, right: cr.right, bottom: ir.bottom };
                    FrameRect(hdc, &r, b);
                    r.left += 1;
                    r.top += 1;
                    r.right -= 1;
                    r.bottom -= 1;
                    FrameRect(hdc, &r, b);
                    DeleteObject(b as HGDIOBJ);
                }
                CDRF_SKIPDEFAULT as isize
            }
            x if x == (CDDS_ITEMPREPAINT | CDDS_SUBITEM) => {
                let (bg, fg) = self.row_colors(cd.nmcd.dwItemSpec as isize);
                cd.clrTextBk = bg;
                cd.clrText = fg;
                cd.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_FOCUS);
                CDRF_NEWFONT as isize
            }
            CDDS_POSTPAINT => {
                // thin lines between the columns, from under the header to the last row
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(c.list, &mut cr);
                let mut hr: RECT = std::mem::zeroed();
                GetWindowRect(c.header, &mut hr);
                let head_h = hr.bottom - hr.top;
                let scroll = GetScrollPos(c.list, SB_HORZ);
                let line = CreateSolidBrush(p.line);
                // thin line under every row (drawn here, once, after all rows)
                let top = SendMessageW(c.list, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
                let per_page = SendMessageW(c.list, LVM_GETCOUNTPERPAGE, 0, 0).max(0) as usize + 1;
                let total = self.view.borrow().len();
                let mut rows_bottom = head_h; // column lines stop at the last row; empty space below stays plain
                for row in top..(top + per_page).min(total) {
                    let mut ir: RECT = std::mem::zeroed();
                    ir.left = LVIR_BOUNDS as i32;
                    if SendMessageW(c.list, LVM_GETITEMRECT, row, &mut ir as *mut RECT as isize) != 0 && ir.bottom > head_h {
                        FillRect(cd.nmcd.hdc, &RECT { left: 0, top: ir.bottom - 1, right: cr.right, bottom: ir.bottom }, line);
                        rows_bottom = rows_bottom.max(ir.bottom);
                    }
                }
                // plain background below the last row, whatever was painted there before
                if rows_bottom < cr.bottom {
                    let bgb = CreateSolidBrush(p.field);
                    FillRect(cd.nmcd.hdc, &RECT { left: 0, top: rows_bottom, right: cr.right, bottom: cr.bottom }, bgb);
                    DeleteObject(bgb as HGDIOBJ);
                }
                let mut x = -scroll;
                for i in 0..COLS.len() - 1 {
                    x += SendMessageW(c.list, LVM_GETCOLUMNWIDTH, i, 0) as i32;
                    if x - 1 >= 0 && x - 1 < cr.right {
                        let r = RECT { left: x - 1, top: head_h, right: x, bottom: rows_bottom.min(cr.bottom) };
                        FillRect(cd.nmcd.hdc, &r, line);
                    }
                }
                DeleteObject(line as HGDIOBJ);
                CDRF_DODEFAULT as isize
            }
            _ => CDRF_DODEFAULT as isize,
        }
    }
}
