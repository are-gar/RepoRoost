//! The notification-area icon, scheduled checks, resuming after the rate limit, and toasts.
//!
//! The icon is shown while "Keep running in the notification area" or "Check for updates every ..."
//! is on (Settings). With the first, closing or minimizing the window hides it; the icon brings it
//! back (click), or offers Check for updates and Exit (right click). New releases found by a check
//! the user did not start (schedule, resume) or while the window is hidden are announced with a
//! toast; clicking it shows the updates.

use super::*;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};

const TRAY_ID: u32 = 1;
/// Sent (as the mouse message) when the toast is clicked: WM_USER + 5.
const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;
const T_OPEN: u32 = 1;
const T_CHECK: u32 = 2;
const T_EXIT: u32 = 3;

/// Copy `text` into a fixed, NUL-terminated UTF-16 field (cut to fit).
fn fill(dst: &mut [u16], text: &str) {
    let max = dst.len() - 1;
    let mut n = 0;
    for (i, c) in text.encode_utf16().take(max).enumerate() {
        dst[i] = c;
        n = i + 1;
    }
    dst[n] = 0;
}

impl App {
    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = self.hwnd.get();
        nid.uID = TRAY_ID;
        nid
    }

    /// Is the notification-area icon wanted (tray mode or scheduled checks)?
    fn tray_wanted(&self) -> bool {
        let s = &self.data.borrow().settings;
        s.tray || s.check_every > 0
    }

    /// Show or hide the notification-area icon to match Settings.
    pub fn update_tray(&self) {
        let want = self.tray_wanted();
        if want == self.tray_on.get() {
            return;
        }
        unsafe {
            if want {
                let mut nid = self.tray_data();
                nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
                nid.uCallbackMessage = WM_TRAY;
                let (cx, cy) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
                nid.hIcon = LoadImageW(self.hinst, 1 as *const u16, IMAGE_ICON, cx, cy, LR_DEFAULTCOLOR) as HICON;
                fill(&mut nid.szTip, APP_NAME);
                self.tray_on.set(Shell_NotifyIconW(NIM_ADD, &nid) != 0);
            } else {
                self.remove_tray();
                // the window may be hidden in the tray right now: never leave it unreachable
                if IsWindowVisible(self.hwnd.get()) == 0 {
                    self.restore_window();
                }
            }
        }
    }

    pub(super) fn remove_tray(&self) {
        if self.tray_on.replace(false) {
            let nid = self.tray_data();
            unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        }
    }

    /// A toast from the notification-area icon (only while the icon is shown).
    pub(super) fn notify(&self, title: &str, text: &str) {
        if !self.tray_on.get() {
            return;
        }
        let mut nid = self.tray_data();
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO;
        fill(&mut nid.szInfoTitle, title);
        fill(&mut nid.szInfo, text);
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
    }

    /// "3 new releases" with the first few names.
    pub(super) fn notify_releases(&self, fresh: &[String]) {
        let title = if fresh.len() == 1 { "New release".to_string() } else { format!("{} new releases", fresh.len()) };
        let mut text = fresh.iter().take(4).cloned().collect::<Vec<_>>().join("\n");
        if fresh.len() > 4 {
            text.push_str(&format!("\nand {} more", fresh.len() - 4));
        }
        self.notify(&title, &text);
    }

    /// The window is on screen (not hidden in the tray, not minimized).
    pub(super) fn window_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd.get()) != 0 && IsIconic(self.hwnd.get()) == 0 }
    }

    pub(super) fn restore_window(&self) {
        let hwnd = self.hwnd.get();
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
            if IsIconic(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }

    /// Close with tray mode on: hide the window; the first time, say where it went.
    pub(super) fn hide_to_tray(&self) {
        unsafe { ShowWindow(self.hwnd.get(), SW_HIDE) };
        if !self.tray_hint.replace(true) {
            let every = self.data.borrow().settings.check_every;
            let more = if every > 0 { format!(" It checks for updates {}.", interval_text(every).to_lowercase()) } else { String::new() };
            self.notify(APP_NAME, &format!("{} keeps running here.{} Right-click the icon to exit.", APP_NAME, more));
        }
    }

    /// Mouse and toast events of the icon.
    pub(super) fn on_tray(&self, lp: LPARAM) {
        match (lp & 0xFFFF) as u32 {
            WM_LBUTTONUP => self.restore_window(),
            NIN_BALLOONUSERCLICK => {
                self.restore_window();
                if self.data.borrow().projects.iter().any(has_update) {
                    // show what the toast was about, in every tab
                    if !self.data.borrow().settings.search_all_tabs {
                        self.data.borrow_mut().settings.search_all_tabs = true;
                        self.persist();
                    }
                    self.set_kind("update");
                }
            }
            WM_RBUTTONUP | WM_CONTEXTMENU => self.tray_menu(),
            _ => {}
        }
    }

    fn tray_menu(&self) {
        let hwnd = self.hwnd.get();
        let cmd = unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING | MF_DEFAULT, T_OPEN as usize, w(&format!("Open {}", APP_NAME)).as_ptr());
            AppendMenuW(menu, MF_STRING | if self.busy.get() { MF_GRAYED } else { 0 }, T_CHECK as usize, w("Check all projects").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, T_EXIT as usize, w("Exit").as_ptr());
            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd); // else the menu does not close when clicking elsewhere
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null()) as u32;
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            cmd
        };
        match cmd {
            T_OPEN => self.restore_window(),
            T_CHECK => {
                self.auto_check.set(!self.window_visible()); // tell the result by toast while hidden
                self.check_projects(None);
            }
            T_EXIT => {
                self.quitting.set(true);
                unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
            }
            _ => {}
        }
    }

    /// Once a minute: start the scheduled check when it is due.
    pub(super) fn auto_tick(&self) {
        let every = self.data.borrow().settings.check_every;
        if every == 0 || self.busy.get() || self.data.borrow().projects.is_empty() {
            return;
        }
        let due = auto_check_due(&self.data.borrow().settings.last_sync, &now_iso(), every);
        // a check that could not finish (offline, rate limit) is not retried before the next interval
        let tried_recently = unix_now() - self.last_auto.get() < every as i64 * 3600;
        if due && !tried_recently {
            self.last_auto.set(unix_now());
            self.auto_check.set(true);
            self.check_projects(None);
        }
    }

    /// Arm the timer for the projects a rate limit left unchecked (now, if they are due already).
    pub(super) fn schedule_resume(&self) {
        let at = {
            let s = &self.data.borrow().settings;
            if s.resume_keys.is_empty() {
                return;
            }
            s.resume_at
        };
        let wait_ms = ((at - unix_now()).clamp(1, 3 * 3600) * 1000) as u32;
        unsafe { SetTimer(self.hwnd.get(), TIMER_RESUME, wait_ms, None) };
    }

    /// The rate limit has reset: check the projects that were left out.
    pub(super) fn resume_tick(&self) {
        unsafe { KillTimer(self.hwnd.get(), TIMER_RESUME) };
        if self.busy.get() {
            unsafe { SetTimer(self.hwnd.get(), TIMER_RESUME, 60_000, None) }; // after the current check
            return;
        }
        let keys = {
            let mut d = self.data.borrow_mut();
            let d = &mut *d;
            take_resume(&mut d.settings, &d.projects, unix_now())
        };
        match keys {
            Some(keys) => {
                self.persist();
                self.auto_check.set(true);
                self.set_status(&format!("The rate limit has reset: checking the {} left out.", plural(keys.len(), "project")));
                self.check_projects(Some(keys));
            }
            None => self.schedule_resume(), // not due yet (the clock moved), or nothing left
        }
    }
}
