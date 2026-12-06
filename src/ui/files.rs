//! Import and export of the project list, and the file dialogs they use.

use super::*;

impl App {
    pub(super) fn import_json(&self) {
        let hwnd = self.hwnd.get();
        let path = match open_file_dialog(hwnd) {
            Some(p) => p,
            None => return,
        };
        let raw: serde_json::Value = match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_IMPORT_BYTES => {
                message_box(hwnd, "Could not read that file as JSON:\nThe file is larger than 5 MB.", MB_OK | MB_ICONERROR);
                return;
            }
            Err(e) => {
                message_box(hwnd, &format!("Could not read that file as JSON:\n{}", e), MB_OK | MB_ICONERROR);
                return;
            }
            Ok(_) => match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())) {
                Ok(v) => v,
                Err(e) => {
                    message_box(hwnd, &format!("Could not read that file as JSON:\n{}", e), MB_OK | MB_ICONERROR);
                    return;
                }
            },
        };
        let (projects, skipped) = match parse_import(&raw) {
            None => {
                message_box(hwnd, "This file has no project list.", MB_OK | MB_ICONERROR);
                return;
            }
            Some((p, _)) if p.is_empty() => {
                message_box(hwnd, "No valid projects found in this file.", MB_OK | MB_ICONERROR);
                return;
            }
            Some(x) => x,
        };
        let note = if skipped > 0 { format!(" ({} entries skipped as invalid or duplicate)", skipped) } else { String::new() };
        let rules = parse_import_rules(&raw).len();
        let tabs = parse_import_tabs(&raw).len();
        let mut extra = Vec::new();
        if rules > 0 {
            extra.push(format!("{} auto-tag rule(s)", rules));
        }
        if tabs > 0 {
            extra.push(format!("{} tab(s)", tabs));
        }
        let found = if extra.is_empty() { String::new() } else { format!(" and {}", extra.join(" and ")) };
        let choice = message_box(
            hwnd,
            &format!(
                "Found {} project(s){}{}.

Yes = Merge: keep your current list and add the new ones
No = Replace: discard your current list and use this file
Cancel = do nothing",
                projects.len(), note, found
            ),
            MB_YESNOCANCEL | MB_ICONQUESTION,
        );
        let replace = match choice {
            IDYES => false,
            IDNO => true,
            _ => return,
        };
        let report = apply_import(&mut self.data.borrow_mut(), &raw, projects, replace);
        if replace {
            self.forget_view();
        }
        let msg = import_message(&report, replace);
        self.persist();
        self.render();
        self.set_status(&format!("{} Click \"Check for updates\" to refresh them.", msg));
    }

    pub(super) fn export_json(&self) {
        let hwnd = self.hwnd.get();
        if self.data.borrow().projects.is_empty() {
            message_box(hwnd, "There are no projects to export yet.", MB_OK | MB_ICONINFORMATION);
            return;
        }
        let path = match save_file_dialog(hwnd, &format!("reporoost_{}.json", today_ymd())) {
            Some(p) => p,
            None => return,
        };
        let payload = {
            let d = self.data.borrow();
            build_export(&d.projects, &d.settings, &now_iso())
        };
        let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
        match write_atomic(std::path::Path::new(&path), &text) {
            Ok(()) => self.set_status(&format!("Exported {} project(s) to {} (token not included).", self.data.borrow().projects.len(), path)),
            Err(e) => {
                message_box(hwnd, &format!("Could not write the file:\n{}", e), MB_OK | MB_ICONERROR);
            }
        }
    }
}

pub(super) fn json_filter() -> Vec<u16> {
    "JSON files (*.json)\0*.json\0All files (*.*)\0*.*\0\0".encode_utf16().collect()
}

pub(super) fn open_file_dialog(owner: HWND) -> Option<String> {
    unsafe {
        let mut buf = vec![0u16; 1024];
        let filter = json_filter();
        let title = w("Import projects (.json)");
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY;
        if GetOpenFileNameW(&mut ofn) != 0 { Some(from_wide_buf(&buf)) } else { None }
    }
}

pub(super) fn save_file_dialog(owner: HWND, initial: &str) -> Option<String> {
    unsafe {
        let mut buf = vec![0u16; 1024];
        for (i, c) in initial.encode_utf16().take(1000).enumerate() {
            buf[i] = c;
        }
        let filter = json_filter();
        let title = w("Export projects (.json)");
        let ext = w("json");
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = owner;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = buf.as_mut_ptr();
        ofn.nMaxFile = buf.len() as u32;
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrDefExt = ext.as_ptr();
        ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY;
        if GetSaveFileNameW(&mut ofn) != 0 { Some(from_wide_buf(&buf)) } else { None }
    }
}

#[allow(dead_code)]
pub(super) fn file_exists(p: &str) -> bool {
    unsafe { GetFileAttributesW(w(p).as_ptr()) != u32::MAX }
}
