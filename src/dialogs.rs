//! Settings, About, Edit tags and Tag settings windows (small modal windows, themed like the main window).

use crate::ui::{make_font, tag_chip_colors, update_colors, App, COLOR_AUTO};
use crate::winutil::*;
use reporoost_core::*;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID_TOKEN: i32 = 301;
const ID_NOTE: i32 = 302;
const ID_LAUNCH: i32 = 303;
const ID_ABOUT: i32 = 304;
const ID_SAVE: i32 = 305;
const ID_CANCEL: i32 = 306;
const ID_COPYVER: i32 = 401;
const ID_CLOSE: i32 = 402;
const ID_LINK: i32 = 403;
const ID_ICON: i32 = 404;
const ID_HEAD: i32 = 405;
const ID_USER: i32 = 307;
const ID_TAGS: i32 = 501;
const ID_ADDTAG: i32 = 502;
const ID_NEWTAG: i32 = 503;
const ID_UPDCOLOR: i32 = 308;
const ID_TOPICS: i32 = 310;
const ID_RULESBTN: i32 = 311;
const ID_RULES: i32 = 601;
const ID_RULESAPPLY: i32 = 602;
const ID_TAGSETBTN: i32 = 312;
const ID_TSLIST: i32 = 701;
const ID_TSRENAME: i32 = 702;
const ID_TSDELETE: i32 = 703;
const ID_STARSMODE: i32 = 313;
const ID_STARFILL: i32 = 314;
const ID_INTERVAL: i32 = 315;
const ID_TRAY: i32 = 316;
const ID_NOTES: i32 = 801;
const ID_NOTESOPEN: i32 = 802;
const STARS_MODES: [&str; 2] = ["Read only", "Two-way sync"];

struct Dlg {
    app: *const App,
    done: Cell<bool>,
    save: Cell<bool>,
    brush: Cell<HBRUSH>,
    field: Cell<HBRUSH>,
    /// Tag window: the pills, where they are drawn (pill, its ✕), and where the first row starts.
    tags: RefCell<Vec<String>>,
    chips: RefCell<Vec<(RECT, RECT)>>,
    chips_top: Cell<i32>,
    /// Index of the pill under the mouse (-1: none); it gets an outline.
    hover: Cell<isize>,
    /// Settings: the update highlight picked (index into UPDATE_COLOR_NAMES), saved with Save.
    upd: Cell<usize>,
    /// Tag window: topics offered as one-click tags, and where their pills are drawn (with the
    /// topic each one adds); `sugg_top` is where their label goes (0: no suggestions shown).
    topics: RefCell<Vec<String>>,
    sugg: RefCell<Vec<(RECT, String)>>,
    sugg_top: Cell<i32>,
    /// Settings: GitHub stars two-way (picked in the menu, saved with Save).
    stars: Cell<bool>,
    /// Name box: what to say when Save is pressed with an empty box ("" = the Rename tag text).
    empty_msg: RefCell<String>,
    /// Text box (tab rule): the text is kept as typed (commas allowed, empty allowed).
    raw: Cell<bool>,
    /// Settings: "Check for updates every" (hours, 0 = off), saved with Save.
    interval: Cell<u32>,
    /// Release notes window: the release page.
    url: RefCell<String>,
}

impl Dlg {
    fn new(app: &App) -> Dlg {
        Dlg { app, done: Cell::new(false), save: Cell::new(false), brush: Cell::new(null_mut()), field: Cell::new(null_mut()), tags: RefCell::new(Vec::new()), chips: RefCell::new(Vec::new()), chips_top: Cell::new(0), hover: Cell::new(-1), upd: Cell::new(0), topics: RefCell::new(Vec::new()), sugg: RefCell::new(Vec::new()), sugg_top: Cell::new(0), stars: Cell::new(false), empty_msg: RefCell::new(String::new()), raw: Cell::new(false), interval: Cell::new(0), url: RefCell::new(String::new()) }
    }
}

fn register(app: &App) {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let class = w("GRT_Dialog");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(dlg_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: app.hinst,
            hIcon: LoadIconW(app.hinst, 1 as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&wc);
    });
}

/// Outer rounded frame of the token box, in dialog pixels.
fn token_frame(app: &App) -> RECT {
    RECT { left: app.s(14), top: app.s(36), right: app.s(14 + 412), bottom: app.s(36 + 26) }
}

/// Outer rounded frame of the username box.
fn user_frame(app: &App) -> RECT {
    RECT { left: app.s(14), top: app.s(170), right: app.s(14 + 412), bottom: app.s(170 + 26) }
}

/// (edit control id, its frame) for every rounded input box (Settings and the tag window; a box
/// that is not in the current window is skipped by the callers). The tag box sits where the token
/// box sits in Settings, a little taller (it holds the Enter button).
fn frames(app: &App) -> [(i32, RECT); 5] {
    [(ID_TOKEN, token_frame(app)), (ID_USER, user_frame(app)), (ID_TAGS, tags_frame(app)), (ID_NEWTAG, token_frame(app)), (ID_RULES, rules_frame(app))]
}

/// Outer rounded frame of the big text box in the Tag rules window.
fn rules_frame(app: &App) -> RECT {
    RECT { left: app.s(14), top: app.s(58), right: app.s(14 + 572), bottom: app.s(58 + 300) }
}

unsafe fn child(dlg: HWND, app: &App, class: &str, text: &str, style: u32, ex: u32, id: i32, x: i32, y: i32, wd: i32, h: i32) -> HWND {
    let s = |v: i32| app.s(v);
    let hw = CreateWindowExW(ex, w(class).as_ptr(), w(text).as_ptr(), WS_CHILD | WS_VISIBLE | style, s(x), s(y), s(wd), s(h), dlg, id as usize as HMENU, app.hinst, null());
    SendMessageW(hw, WM_SETFONT, app.fonts.get().ui as usize, 1);
    if class == "BUTTON" {
        let dark = app.dark.get();
        let sub = if style & (BS_AUTOCHECKBOX as u32) == BS_AUTOCHECKBOX as u32 && dark { "" } else if dark { "DarkMode_Explorer" } else { "Explorer" };
        SetWindowTheme(hw, w(sub).as_ptr(), if sub.is_empty() { w("").as_ptr() } else { null() });
    }
    hw
}

unsafe fn make_dialog(app: &App, parent: HWND, title: &str, cw: i32, ch: i32, state: &Dlg) -> HWND {
    register(app);
    let mut rc = RECT { left: 0, top: 0, right: app.s(cw), bottom: app.s(ch) };
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
    AdjustWindowRectExForDpi(&mut rc, style, 0, WS_EX_DLGMODALFRAME, app.dpi.get());
    let (ww, wh) = (rc.right - rc.left, rc.bottom - rc.top);
    let mut pr: RECT = std::mem::zeroed();
    GetWindowRect(parent, &mut pr);
    let x = pr.left + ((pr.right - pr.left) - ww) / 2;
    let y = pr.top + ((pr.bottom - pr.top) - wh) / 3;
    CreateWindowExW(WS_EX_DLGMODALFRAME, w("GRT_Dialog").as_ptr(), w(title).as_ptr(), style | WS_CLIPCHILDREN, x.max(0), y.max(0), ww, wh, parent, null_mut(), app.hinst, state as *const Dlg as *const std::ffi::c_void)
}

unsafe fn run_modal(parent: HWND, dlg: HWND, st: &Dlg, app: &App) {
    app.set_titlebar(dlg, app.dark.get());
    EnableWindow(parent, 0);
    ShowWindow(dlg, SW_SHOW);
    UpdateWindow(dlg);
    let mut msg: MSG = std::mem::zeroed();
    while !st.done.get() {
        let r = GetMessageW(&mut msg, null_mut(), 0, 0);
        if r == 0 {
            PostQuitMessage(msg.wParam as i32); // the main window is closing
            break;
        }
        if r < 0 {
            break;
        }
        if IsDialogMessageW(dlg, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    EnableWindow(parent, 1);
    DestroyWindow(dlg);
    SetForegroundWindow(parent);
}

pub fn show_settings(app: &App) {
    unsafe {
        let parent = app.hwnd.get();
        let st = Dlg::new(app);
        let dlg = make_dialog(app, parent, "Settings", 440, 656, &st);
        if dlg.is_null() {
            return;
        }
        let (token, launch, user) = {
            let d = app.data.borrow();
            (d.settings.token.clone(), d.settings.check_on_launch, d.settings.github_user.clone())
        };
        child(dlg, app, "STATIC", "GitHub token (optional, used for github.com only)", SS_LEFT as u32, 0, 300, 14, 14, 412, 18);
        let edit = child(dlg, app, "EDIT", "", (WS_TABSTOP | ES_AUTOHSCROLL as u32 | ES_PASSWORD as u32) as u32, 0, ID_TOKEN, 22, 40, 396, 18);
        SetWindowTextW(edit, w(&token).as_ptr());
        SendMessageW(edit, EM_SETLIMIT, 200, 0);
        child(
            dlg, app, "STATIC",
            "Optional. With a token, GitHub projects are checked 50 at a time (GraphQL) and the API limit is 5,000 an hour instead of 60. Needed for two-way GitHub stars (Starring: Read and write). Stored encrypted for your Windows account and never exported.",
            SS_LEFT as u32, 0, ID_NOTE, 14, 68, 412, 74,
        );
        child(dlg, app, "STATIC", "GitHub username for Sync stars (blank = the token's owner)", SS_LEFT as u32, 0, 308, 14, 148, 412, 18);
        let user_edit = child(dlg, app, "EDIT", "", (WS_TABSTOP | ES_AUTOHSCROLL as u32) as u32, 0, ID_USER, 22, 174, 396, 18);
        SetWindowTextW(user_edit, w(&user).as_ptr());
        SendMessageW(user_edit, EM_SETLIMIT, 100, 0);
        let cb = child(dlg, app, "BUTTON", "Sync stars and check for updates when the app starts", WS_TABSTOP | BS_AUTOCHECKBOX as u32, 0, ID_LAUNCH, 14, 204, 412, 22);
        SendMessageW(cb, BM_SETCHECK, if launch { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        let tcb = child(dlg, app, "BUTTON", "Tag new projects with their topics (GitHub, GitLab, Gitea)", WS_TABSTOP | BS_AUTOCHECKBOX as u32, 0, ID_TOPICS, 14, 228, 412, 22);
        let topics_on = app.data.borrow().settings.topics_as_tags;
        SendMessageW(tcb, BM_SETCHECK, if topics_on { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        // highlight of rows with an update: a button that opens a menu of colours
        st.upd.set(update_color_index(&app.data.borrow().settings.update_color));
        child(dlg, app, "STATIC", "Highlight for projects with an update:", SS_LEFT | SS_CENTERIMAGE, 0, 309, 14, 258, 240, 28);
        child(dlg, app, "BUTTON", &format!("{}  \u{25BE}", UPDATE_COLOR_NAMES[st.upd.get()]), WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_UPDCOLOR, 426 - 140, 258, 140, 28);
        // GitHub stars: read only, or two-way (adding stars, removing unstars); and a one-time
        // "star the ones added by hand"
        st.stars.set(app.data.borrow().settings.stars_two_way);
        child(dlg, app, "STATIC", "GitHub stars:", SS_LEFT | SS_CENTERIMAGE, 0, 309, 14, 298, 90, 28);
        child(dlg, app, "BUTTON", "Star hand-added projects...", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_STARFILL, 426 - 140 - 8 - 170, 298, 170, 28);
        child(dlg, app, "BUTTON", &format!("{}  \u{25BE}", STARS_MODES[st.stars.get() as usize]), WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_STARSMODE, 426 - 140, 298, 140, 28);
        // what each mode does and the token it needs (grey, like the token note)
        child(
            dlg, app, "STATIC",
            "Read only: Sync stars reads your stars; adding or removing projects here never changes them. Token: optional (public repositories, read-only; add Account permissions > Starring: Read-only to sync your own stars with the username left blank).",
            SS_LEFT | 0x80, 0, ID_NOTE, 14, 332, 412, 74,
        );
        child(
            dlg, app, "STATIC",
            "Two-way sync: adding a GitHub project stars it, removing one unstars it, and \"Star hand-added projects...\" stars the ones you added before. Token: required, with Account permissions > Starring: Read and write.",
            SS_LEFT | 0x80, 0, ID_NOTE, 14, 410, 412, 58,
        );
        // checks while the app runs, and the notification-area icon
        let (every, tray) = {
            let s = &app.data.borrow().settings;
            (s.check_every, s.tray)
        };
        st.interval.set(every);
        child(dlg, app, "STATIC", "Check every project for updates while running:", SS_LEFT | SS_CENTERIMAGE, 0, 309, 14, 474, 270, 28);
        child(dlg, app, "BUTTON", &format!("{}  \u{25BE}", interval_text(every)), WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_INTERVAL, 426 - 140, 474, 140, 28);
        let tray_cb = child(dlg, app, "BUTTON", "Keep running in the notification area when closed", WS_TABSTOP | BS_AUTOCHECKBOX as u32, 0, ID_TRAY, 14, 506, 412, 22);
        SendMessageW(tray_cb, BM_SETCHECK, if tray { BST_CHECKED } else { BST_UNCHECKED } as usize, 0);
        child(
            dlg, app, "STATIC",
            "New releases found while the window is hidden, or by a scheduled check, are announced with a notification.",
            SS_LEFT | 0x80, 0, ID_NOTE, 14, 530, 412, 36,
        );
        child(dlg, app, "STATIC", "Tags:", SS_LEFT | SS_CENTERIMAGE, 0, 309, 14, 572, 60, 28);
        child(dlg, app, "BUTTON", "Tag rules...", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_RULESBTN, 426 - 140 - 8 - 140, 572, 140, 28);
        child(dlg, app, "BUTTON", "Tag settings...", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_TAGSETBTN, 426 - 140, 572, 140, 28);
        child(dlg, app, "BUTTON", "About", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_ABOUT, 14, 614, 84, 28);
        child(dlg, app, "BUTTON", "Save", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_SAVE, 426 - 84 - 8 - 84, 614, 84, 28);
        child(dlg, app, "BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_CANCEL, 426 - 84, 614, 84, 28);
        SetFocus(edit);
        run_modal_keep(parent, dlg, &st, app, edit);
        if st.save.get() {
            // read back before the window is destroyed: run_modal_keep stored them
        }
    }
}

// The values must be read before the window is destroyed, so the modal loop for Settings
// collects them when Save is pressed (see dlg_proc, ID_SAVE).
unsafe fn run_modal_keep(parent: HWND, dlg: HWND, st: &Dlg, app: &App, _edit: HWND) {
    run_modal(parent, dlg, st, app);
}

/// What the rules box shows when there are no rules yet.
const RULES_EXAMPLE: &str = "# One rule per line:   Tags: words\n# Examples (remove the # in front to use one):\n# Port, Games: recomp*, static recompilation, native port\n# Dual Screen: dual screen, dualscreen, ayn thor";

/// The Tag rules window: edit the auto-tag rules as text, save them, or apply them to every
/// project (after a preview).
pub fn show_rules(app: &App, parent: HWND) {
    unsafe {
        let st = Dlg::new(app);
        let dlg = make_dialog(app, parent, "Tag rules", 600, 470, &st);
        if dlg.is_null() {
            return;
        }
        child(
            dlg, app, "STATIC",
            "Projects whose name, description or topics contain one of the words get the tags. One rule per line: tags, a colon, then the words (both separated by commas).",
            SS_LEFT | 0x80, 0, 300, 14, 12, 572, 40,
        );
        let edit = child(dlg, app, "EDIT", "", WS_TABSTOP | WS_VSCROLL | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32, 0, ID_RULES, 22, 64, 556, 288);
        SendMessageW(edit, EM_SETLIMIT, 200_000, 0);
        let rules = app.data.borrow().settings.tag_rules.clone();
        let text = if rules.is_empty() { RULES_EXAMPLE.to_string() } else { rules_to_text(&rules) };
        SetWindowTextW(edit, w(&text.replace('\n', "\r\n")).as_ptr());
        child(
            dlg, app, "STATIC",
            "Words match whole words in any case; punctuation counts as a space, and a * at the end matches the start of a word (recomp* finds recompiled). Rules tag projects you add or star-sync from now on, and only ever add tags. Lines starting with # are ignored.",
            SS_LEFT | 0x80, 0, ID_NOTE, 14, 366, 572, 54,
        );
        child(dlg, app, "BUTTON", "Apply to all projects...", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_RULESAPPLY, 14, 428, 170, 28);
        child(dlg, app, "BUTTON", "Save", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_SAVE, 586 - 84 - 8 - 84, 428, 84, 28);
        child(dlg, app, "BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_CANCEL, 586 - 84, 428, 84, 28);
        SetFocus(edit);
        run_modal(parent, dlg, &st, app);
    }
}

/// The rules typed in the Tag rules window, or None (after saying what is wrong) if a line cannot
/// be read.
unsafe fn typed_rules(hwnd: HWND) -> Option<Vec<TagRule>> {
    let (rules, errors) = parse_rules_text(&text_of(GetDlgItem(hwnd, ID_RULES)));
    if errors.is_empty() {
        return Some(rules);
    }
    let more = if errors.len() > 10 { format!("\n... and {} more", errors.len() - 10) } else { String::new() };
    let text = format!(
        "Some lines could not be read:\n\n{}{}\n\nWrite each rule as   Tags: words   for example\nPort, Games: recomp*, native port",
        errors.iter().take(10).cloned().collect::<Vec<_>>().join("\n"), more
    );
    message_box(hwnd, &text, MB_OK | MB_ICONERROR);
    SetFocus(GetDlgItem(hwnd, ID_RULES));
    None
}

pub fn show_about(app: &App, parent: HWND) {
    unsafe {
        let st = Dlg::new(app);
        // The address is long: measure it (font and DPI as they are now) and widen the window if needed.
        let hdc = GetDC(parent);
        let url_px = app.text_width(hdc, REPO_URL);
        ReleaseDC(parent, hdc);
        let cw = (80 + url_px * 96 / app.dpi.get() as i32 + 8 + 16).max(430);
        let inner = cw - 80 - 16;
        let dlg = make_dialog(app, parent, &format!("About {}", APP_NAME), cw, 232, &st);
        if dlg.is_null() {
            return;
        }
        let icon = child(dlg, app, "STATIC", "", SS_ICON as u32, 0, ID_ICON, 16, 16, 48, 48);
        let hicon = LoadImageW(app.hinst, 1 as *const u16, IMAGE_ICON, app.s(48), app.s(48), LR_DEFAULTCOLOR);
        SendMessageW(icon, STM_SETIMAGE, IMAGE_ICON as usize, hicon as isize);
        let head = child(dlg, app, "STATIC", APP_NAME, SS_LEFT as u32, 0, ID_HEAD, 80, 14, inner, 26);
        SendMessageW(head, WM_SETFONT, make_font("Segoe UI", 14, 700, app.dpi.get()) as usize, 1);
        child(dlg, app, "STATIC", &format!("Version {}", APP_VERSION), SS_LEFT as u32, 0, 410, 80, 42, inner, 18);
        child(
            dlg, app, "STATIC",
            "New releases from the GitHub, GitLab, Codeberg and Gitea projects you follow, with tags, tag rules, star sync and duplicate detection. Based on GitHub Release Tracker by santosasarno-code. MIT License.",
            SS_LEFT as u32, 0, ID_NOTE, 80, 66, inner, 74,
        );
        child(dlg, app, "STATIC", REPO_URL, SS_LEFT as u32 | SS_NOTIFY as u32, 0, ID_LINK, 80, 144, inner, 18);
        child(dlg, app, "BUTTON", "Copy version", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_COPYVER, cw - 16 - 84 - 8 - 96, 188, 96, 28);
        child(dlg, app, "BUTTON", "Close", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_CLOSE, cw - 16 - 84, 188, 84, 28);
        run_modal(parent, dlg, &st, app);
    }
}

/// The Rename tag window: a box holding the tag's name. Returns the new name on Save (cleaned and
/// not empty), None on Cancel. `count` is how many projects carry the tag.
pub fn show_rename_tag(app: &App, parent: HWND, old: &str, count: usize) -> Option<String> {
    unsafe {
        let st = Dlg::new(app);
        let dlg = make_dialog(app, parent, "Rename tag", 440, 168, &st);
        if dlg.is_null() {
            return None;
        }
        let head: String = old.chars().take(40).collect();
        let used = format!("{} project{}", count, if count == 1 { "" } else { "s" });
        child(dlg, app, "STATIC", &format!("New name for the tag \"{}\" (used by {}):", head, used), SS_LEFT | SS_ENDELLIPSIS | 0x80, 0, 500, 14, 14, 412, 18);
        let edit = child(dlg, app, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, ID_NEWTAG, 22, 40, 396, 18);
        SendMessageW(edit, EM_SETLIMIT, MAX_TAG_LEN * 2, 0);
        SetWindowTextW(edit, w(old).as_ptr());
        child(
            dlg, app, "STATIC",
            "Every project with this tag gets the new name. If you pick the name of a tag that already exists, the two tags are merged into one.",
            SS_LEFT | 0x80, 0, ID_NOTE, 14, 70, 412, 40,
        );
        child(dlg, app, "BUTTON", "Rename", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_SAVE, 426 - 84 - 8 - 84, 124, 84, 28);
        child(dlg, app, "BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_CANCEL, 426 - 84, 124, 84, 28);
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL, 0, -1); // all selected: typing replaces the old name
        run_modal(parent, dlg, &st, app);
        if st.save.get() { st.tags.borrow().first().cloned() } else { None }
    }
}

/// A small window with one name box (new tab, rename tab). Returns the name typed on OK (cleaned
/// like a tag, not empty), None on Cancel.
pub fn show_name_box(app: &App, parent: HWND, title: &str, prompt: &str, initial: &str, note: &str, ok: &str) -> Option<String> {
    unsafe {
        let st = Dlg::new(app);
        *st.empty_msg.borrow_mut() = "Type a name.".to_string();
        let dlg = make_dialog(app, parent, title, 440, 168, &st);
        if dlg.is_null() {
            return None;
        }
        child(dlg, app, "STATIC", prompt, SS_LEFT | SS_ENDELLIPSIS | 0x80, 0, 500, 14, 14, 412, 18);
        let edit = child(dlg, app, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, ID_NEWTAG, 22, 40, 396, 18);
        SendMessageW(edit, EM_SETLIMIT, MAX_TAG_LEN * 2, 0);
        SetWindowTextW(edit, w(initial).as_ptr());
        child(dlg, app, "STATIC", note, SS_LEFT | 0x80, 0, ID_NOTE, 14, 70, 412, 40);
        child(dlg, app, "BUTTON", ok, WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_SAVE, 426 - 84 - 8 - 84, 124, 84, 28);
        child(dlg, app, "BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_CANCEL, 426 - 84, 124, 84, 28);
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL, 0, -1);
        run_modal(parent, dlg, &st, app);
        if st.save.get() { st.tags.borrow().first().cloned() } else { None }
    }
}

/// Like `show_name_box`, but the text is returned as typed (commas allowed, may be empty): for lists
/// such as a tab rule's tags.
pub fn show_text_box(app: &App, parent: HWND, title: &str, prompt: &str, initial: &str, note: &str, ok: &str) -> Option<String> {
    unsafe {
        let st = Dlg::new(app);
        st.raw.set(true);
        let dlg = make_dialog(app, parent, title, 440, 188, &st);
        if dlg.is_null() {
            return None;
        }
        child(dlg, app, "STATIC", prompt, SS_LEFT | SS_ENDELLIPSIS | 0x80, 0, 500, 14, 14, 412, 18);
        let edit = child(dlg, app, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, ID_NEWTAG, 22, 40, 396, 18);
        SendMessageW(edit, EM_SETLIMIT, 600, 0);
        SetWindowTextW(edit, w(initial).as_ptr());
        child(dlg, app, "STATIC", note, SS_LEFT | 0x80, 0, ID_NOTE, 14, 70, 412, 60);
        child(dlg, app, "BUTTON", ok, WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_SAVE, 426 - 84 - 8 - 84, 144, 84, 28);
        child(dlg, app, "BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_CANCEL, 426 - 84, 144, 84, 28);
        SetFocus(edit);
        SendMessageW(edit, EM_SETSEL, 0, -1);
        run_modal(parent, dlg, &st, app);
        if st.save.get() { st.tags.borrow().first().cloned() } else { None }
    }
}

/// The Release notes window: the notes of a project's current release as text, with a button that
/// opens the release page.
pub fn show_notes(app: &App, name: &str, notes: &ReleaseNotes) {
    unsafe {
        let st = Dlg::new(app);
        *st.url.borrow_mut() = notes.url.clone();
        let title = format!("{} {}", name, if notes.tag.is_empty() { &notes.title } else { &notes.tag });
        let dlg = make_dialog(app, app.hwnd.get(), &title, 640, 520, &st);
        if dlg.is_null() {
            return;
        }
        let head = child(dlg, app, "STATIC", &notes.title, SS_LEFT | SS_ENDELLIPSIS | 0x80, 0, ID_HEAD, 14, 10, 612, 26);
        SendMessageW(head, WM_SETFONT, make_font("Segoe UI", 12, 700, app.dpi.get()) as usize, 1);
        let edit = child(
            dlg, app, "EDIT", "",
            WS_TABSTOP | WS_VSCROLL | WS_BORDER | ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32,
            0, ID_NOTES, 14, 42, 612, 422,
        );
        SendMessageW(edit, EM_SETLIMIT, 0, 0);
        SetWindowTextW(edit, w(&notes.display().replace('\n', "\r\n")).as_ptr());
        child(dlg, app, "BUTTON", "Open release page", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_NOTESOPEN, 14, 478, 150, 28);
        let close = child(dlg, app, "BUTTON", "Close", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_CLOSE, 626 - 84, 478, 84, 28);
        SetFocus(close);
        run_modal(app.hwnd.get(), dlg, &st, app);
    }
}

/// The Tag settings window: every tag in use with its project count; rename it or delete it in
/// every project. Kept out of the right-click menus so a tag is not removed everywhere by a
/// slip of the mouse. `select` is the tag to start on (the pill that was right-clicked).
pub fn show_tag_settings(app: &App, parent: HWND, select: Option<&str>) {
    unsafe {
        let st = Dlg::new(app);
        let dlg = make_dialog(app, parent, "Tag settings", 440, 420, &st);
        if dlg.is_null() {
            return;
        }
        child(
            dlg, app, "STATIC",
            "Rename or delete a tag in every project that has it. Changes are saved right away. (To take a tag off one project, right-click its pill or use Edit tags.)",
            SS_LEFT | 0x80, 0, ID_NOTE, 14, 12, 412, 40,
        );
        let list = child(dlg, app, "LISTBOX", "", WS_TABSTOP | WS_VSCROLL | WS_BORDER | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32 | LBS_USETABSTOPS as u32, 0, ID_TSLIST, 14, 60, 412, 260);
        SetWindowTheme(list, w(if app.dark.get() { "DarkMode_Explorer" } else { "Explorer" }).as_ptr(), null());
        child(dlg, app, "BUTTON", "Rename for all projects...", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_TSRENAME, 14, 332, 200, 28);
        child(dlg, app, "BUTTON", "Delete from all projects...", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_TSDELETE, 14 + 200 + 12, 332, 200, 28);
        child(dlg, app, "BUTTON", "Close", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_CLOSE, 426 - 84, 378, 84, 28);
        fill_tag_settings(dlg, &st, app, select);
        SetFocus(list);
        run_modal(parent, dlg, &st, app);
    }
}

/// (Re)fill the Tag settings list, selecting `select` if it is still there (else the first tag),
/// and enable the buttons only when a tag is selected.
unsafe fn fill_tag_settings(dlg: HWND, st: &Dlg, app: &App, select: Option<&str>) {
    let list = GetDlgItem(dlg, ID_TSLIST);
    let all = all_tags(&app.data.borrow().projects);
    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    // one tab stop (in dialog units) at the right, for the project count
    let stops: [i32; 1] = [186];
    SendMessageW(list, LB_SETTABSTOPS, 1, stops.as_ptr() as isize);
    for (t, n) in &all {
        let line = format!("{}\t{} project{}", t, n, if *n == 1 { "" } else { "s" });
        SendMessageW(list, LB_ADDSTRING, 0, w(&line).as_ptr() as isize);
    }
    let pick = select.and_then(|s| all.iter().position(|(t, _)| t.eq_ignore_ascii_case(s))).unwrap_or(0);
    *st.tags.borrow_mut() = all.into_iter().map(|(t, _)| t).collect();
    let has = !st.tags.borrow().is_empty();
    if has {
        SendMessageW(list, LB_SETCURSEL, pick, 0);
        SendMessageW(list, LB_SETTOPINDEX, pick.saturating_sub(3), 0);
    }
    EnableWindow(GetDlgItem(dlg, ID_TSRENAME), has as i32);
    EnableWindow(GetDlgItem(dlg, ID_TSDELETE), has as i32);
}

/// The tag selected in the Tag settings list.
unsafe fn tag_settings_pick(dlg: HWND, st: &Dlg) -> Option<String> {
    let i = SendMessageW(GetDlgItem(dlg, ID_TSLIST), LB_GETCURSEL, 0, 0);
    if i < 0 {
        return None;
    }
    st.tags.borrow().get(i as usize).cloned()
}

/// The tag window. Type a tag (or several, with commas) and press Enter or the Enter button: it
/// becomes a pill below the box. The ✕ on a pill takes it away again. `initial` are the pills to
/// start with, `count` how many projects are being edited, `known` every tag in use (a reminder).
/// Returns the pills on Save, None on Cancel.
pub fn show_tags(app: &App, title: &str, initial: &[String], count: usize, known: &[(String, usize)], topics: &[String]) -> Option<Vec<String>> {
    unsafe {
        let parent = app.hwnd.get();
        let st = Dlg::new(app);
        *st.tags.borrow_mut() = initial.to_vec();
        *st.topics.borrow_mut() = topics.to_vec();
        let dlg = make_dialog(app, parent, "Edit tags", DLG_W, 200, &st);
        if dlg.is_null() {
            return None;
        }
        let head: String = title.chars().take(70).collect();
        child(dlg, app, "STATIC", &format!("{} (separate tags with commas)", head), SS_LEFT | SS_ENDELLIPSIS | 0x80 /* SS_NOPREFIX */, 0, 500, 14, 14, DLG_W - 28, 18);
        let fr = tags_frame(app);
        let edit = child(dlg, app, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, ID_TAGS, 22, 43, DLG_W - 28 - 16 - ENTER_W - 8, 18);
        SendMessageW(edit, EM_SETLIMIT, MAX_TAGS * (MAX_TAG_LEN + 2), 0);
        let cue = w("Type a tag, then press Enter");
        SendMessageW(edit, EM_SETCUEBANNER, 0, cue.as_ptr() as isize);
        // the Enter button sits inside the rounded box, on the right
        let enter = child(dlg, app, "BUTTON", "Enter", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_ADDTAG, 0, 0, ENTER_W, 24);
        let bh = app.s(24);
        MoveWindow(enter, fr.right - app.s(4) - app.s(ENTER_W), fr.top + (fr.bottom - fr.top - bh) / 2, app.s(ENTER_W), bh, 0);
        let mut note = String::new();
        if count > 1 {
            note.push_str("Below are the tags all selected projects share. Tags you add go to all of them, tags you remove are removed from all of them; their other tags stay. ");
        }
        if known.is_empty() {
            note.push_str("No tags in use yet. Example: Android, Gaming, Tools");
        } else {
            let mut list = String::new();
            for (i, (t, _)) in known.iter().enumerate() {
                if list.chars().count() + t.chars().count() > 160 {
                    list.push_str(&format!(" and {} more", known.len() - i));
                    break;
                }
                if i > 0 {
                    list.push_str(", ");
                }
                list.push_str(t);
            }
            note.push_str(&format!("In use: {}", list));
        }
        note.push_str("
Right-click a tag below to change its color.");
        // the note wraps: measure how tall it is, so the pills start right below it
        let hdc = GetDC(dlg);
        let old = SelectObject(hdc, app.fonts.get().ui as HGDIOBJ);
        let nw = w(&note);
        let mut nr = RECT { left: 0, top: 0, right: app.s(DLG_W - 28), bottom: 0 };
        DrawTextW(hdc, nw.as_ptr(), -1, &mut nr, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(hdc, old);
        ReleaseDC(dlg, hdc);
        let note_h = nr.bottom - nr.top;
        let nh = CreateWindowExW(0, w("STATIC").as_ptr(), nw.as_ptr(), WS_CHILD | WS_VISIBLE | SS_LEFT | 0x80, app.s(14), fr.bottom + app.s(8), app.s(DLG_W - 28), note_h, dlg, ID_NOTE as usize as HMENU, app.hinst, null());
        SendMessageW(nh, WM_SETFONT, app.fonts.get().ui as usize, 1);
        st.chips_top.set(fr.bottom + app.s(8) + note_h + app.s(12));
        child(dlg, app, "BUTTON", "Save", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, ID_SAVE, 0, 0, 84, 28);
        child(dlg, app, "BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, ID_CANCEL, 0, 0, 84, 28);
        tags_relayout(dlg, &st, app);
        SetFocus(edit);
        run_modal(parent, dlg, &st, app);
        if st.save.get() { Some(st.tags.borrow().clone()) } else { None }
    }
}

/// Width of the tag window and of its Enter button (96-DPI units).
const DLG_W: i32 = 440;
const ENTER_W: i32 = 72;

/// Outer rounded frame of the tag box (with the Enter button inside it).
fn tags_frame(app: &App) -> RECT {
    RECT { left: app.s(14), top: app.s(36), right: app.s(DLG_W - 14), bottom: app.s(36 + 32) }
}

/// Place the pills (wrapping onto more rows as needed), then the Save / Cancel buttons below them,
/// and fit the window's height to it all.
unsafe fn tags_relayout(dlg: HWND, st: &Dlg, app: &App) {
    let (left, right) = (app.s(14), app.s(DLG_W - 14));
    let (chip_h, gap, row_gap) = (app.s(26), app.s(6), app.s(8));
    let xd = app.s(16); // the round ✕ button
    let hdc = GetDC(dlg);
    let mut rects = Vec::new();
    let (mut x, mut y) = (left, st.chips_top.get());
    for t in st.tags.borrow().iter() {
        let wd = (app.s(10) + app.text_width(hdc, t) + app.s(6) + xd + app.s(5)).min(right - left);
        if x > left && x + wd > right {
            x = left;
            y += chip_h + row_gap;
        }
        let chip = RECT { left: x, top: y, right: x + wd, bottom: y + chip_h };
        let xr = RECT { left: chip.right - app.s(5) - xd, top: y + (chip_h - xd) / 2, right: chip.right - app.s(5), bottom: y + (chip_h - xd) / 2 + xd };
        rects.push((chip, xr));
        x += wd + gap;
    }
    // topics not yet used as tags: a label, then small "+ topic" pills that add them with one click
    let have: Vec<String> = st.tags.borrow().iter().map(|t| t.to_lowercase()).collect();
    let offer: Vec<String> = st.topics.borrow().iter().filter(|t| !have.contains(&t.to_lowercase())).cloned().collect();
    let mut sugg = Vec::new();
    let mut bottom = y + chip_h;
    if offer.is_empty() {
        st.sugg_top.set(0);
    } else {
        let label_top = bottom + app.s(16);
        st.sugg_top.set(label_top);
        let sh = app.s(24);
        let (mut sx, mut sy) = (left, label_top + app.s(22));
        for t in offer {
            let wd = (app.text_width(hdc, &format!("+ {}", t)) + app.s(20)).min(right - left);
            if sx > left && sx + wd > right {
                sx = left;
                sy += sh + app.s(6);
            }
            sugg.push((RECT { left: sx, top: sy, right: sx + wd, bottom: sy + sh }, t));
            sx += wd + gap;
        }
        bottom = sy + sh;
    }
    ReleaseDC(dlg, hdc);
    *st.chips.borrow_mut() = rects;
    *st.sugg.borrow_mut() = sugg;
    st.hover.set(-1); // the pills moved; the next mouse move finds the one under it
    let buttons_top = bottom + app.s(18);
    let (bw, bh) = (app.s(84), app.s(28));
    MoveWindow(GetDlgItem(dlg, ID_CANCEL), right - bw, buttons_top, bw, bh, 1);
    MoveWindow(GetDlgItem(dlg, ID_SAVE), right - bw - app.s(8) - bw, buttons_top, bw, bh, 1);
    let mut rc = RECT { left: 0, top: 0, right: app.s(DLG_W), bottom: buttons_top + bh + app.s(14) };
    AdjustWindowRectExForDpi(&mut rc, WS_POPUP | WS_CAPTION | WS_SYSMENU, 0, WS_EX_DLGMODALFRAME, app.dpi.get());
    SetWindowPos(dlg, null_mut(), 0, 0, rc.right - rc.left, rc.bottom - rc.top, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    InvalidateRect(dlg, null(), 1);
}

/// Paint the pills of the tag window: tag text on the left, a round ✕ on the right.
unsafe fn paint_tag_chips(hdc: HDC, st: &Dlg, app: &App) {
    let p = app.pal();
    let tags = st.tags.borrow();
    let chips = st.chips.borrow();
    let old_font = SelectObject(hdc, app.fonts.get().ui as HGDIOBJ);
    SetBkMode(hdc, TRANSPARENT as i32);
    if tags.is_empty() {
        SetTextColor(hdc, p.sub_fg);
        let t = w("No tags yet.");
        let top = st.chips_top.get();
        let mut r = RECT { left: app.s(14), top, right: app.s(DLG_W - 14), bottom: top + app.s(26) };
        DrawTextW(hdc, t.as_ptr(), -1, &mut r, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    }
    for (i, (t, (chip, xr))) in tags.iter().zip(chips.iter()).enumerate() {
        let (bg, fg) = tag_chip_colors(app.dark.get(), app.tag_slot(t));
        // smooth pill with the round ✕ (a circle in the text colour, the cross in the pill colour);
        // the pill under the mouse gets an outline
        let outline = if st.hover.get() == i as isize { Some(app.hover_outline()) } else { None };
        app.paint_pill(hdc, *chip, p.bg, bg, outline, Some((*xr, fg, bg)));
        SelectObject(hdc, app.fonts.get().ui as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, fg);
        app.draw_pill_text(hdc, t, chip.left + app.s(10), xr.left - app.s(6), *chip, DT_LEFT);
    }
    // topic suggestions: neutral outlined pills, "+ topic"
    if st.sugg_top.get() > 0 {
        SelectObject(hdc, app.fonts.get().ui as HGDIOBJ);
        SetTextColor(hdc, p.sub_fg);
        let label = w("Suggested from the project's topics (click to add):");
        let top = st.sugg_top.get();
        let mut lr = RECT { left: app.s(14), top, right: app.s(DLG_W - 14), bottom: top + app.s(18) };
        DrawTextW(hdc, label.as_ptr(), -1, &mut lr, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        for (r, t) in st.sugg.borrow().iter() {
            app.paint_pill(hdc, *r, p.bg, p.field, Some(p.border), None);
            SelectObject(hdc, app.fonts.get().ui as HGDIOBJ);
            SetBkMode(hdc, TRANSPARENT as i32);
            SetTextColor(hdc, p.fg);
            app.draw_pill_text(hdc, &format!("+ {}", t), r.left + app.s(10), r.right - app.s(10), *r, DT_CENTER);
        }
    }
    SelectObject(hdc, old_font);
}

/// The tag box text becomes pills. False (and a message) if that would pass MAX_TAGS.
unsafe fn add_typed_tags(dlg: HWND, st: &Dlg, app: &App) -> bool {
    let edit = GetDlgItem(dlg, ID_TAGS);
    let typed = parse_tags(&text_of(edit));
    if typed.is_empty() {
        SetWindowTextW(edit, w("").as_ptr());
        return true;
    }
    let merged = {
        let cur = st.tags.borrow();
        // a new spelling of a tag that is already there replaces it
        let mut all: Vec<&str> = typed.iter().map(|s| s.as_str()).collect();
        all.extend(cur.iter().map(|s| s.as_str()));
        let distinct: std::collections::HashSet<String> = all.iter().map(|s| s.to_lowercase()).collect();
        if distinct.len() > MAX_TAGS {
            None
        } else {
            Some(clean_tags(all))
        }
    };
    match merged {
        None => {
            message_box(dlg, &format!("A project can have at most {} tags.", MAX_TAGS), MB_OK | MB_ICONINFORMATION);
            false
        }
        Some(m) => {
            *st.tags.borrow_mut() = m;
            SetWindowTextW(edit, w("").as_ptr());
            tags_relayout(dlg, st, app);
            SetFocus(edit);
            true
        }
    }
}

unsafe fn text_of(h: HWND) -> String {
    let n = GetWindowTextLengthW(h) as usize;
    let mut buf = vec![0u16; n + 2];
    GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    from_wide_buf(&buf)
}

unsafe extern "system" fn dlg_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE || msg == WM_CREATE {
        if msg == WM_CREATE {
            let cs = &*(lp as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Dlg;
    if st.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &*st;
    let app = &*st.app;
    let p = app.pal();
    match msg {
        WM_ERASEBKGND => {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            if st.brush.get().is_null() {
                st.brush.set(CreateSolidBrush(p.bg));
            }
            FillRect(wp as HDC, &rc, st.brush.get());
            for (id, fr) in frames(app) {
                let edit = GetDlgItem(hwnd, id);
                if edit.is_null() {
                    continue;
                }
                // rounded frame around the input box (the edit control itself is borderless)
                let fill = CreateSolidBrush(p.field);
                let pen = CreatePen(PS_SOLID, 1, if GetFocus() == edit { p.sel_line } else { p.border });
                let (ob, op) = (SelectObject(wp as HDC, fill as HGDIOBJ), SelectObject(wp as HDC, pen as HGDIOBJ));
                let e = app.s(8);
                RoundRect(wp as HDC, fr.left, fr.top, fr.right, fr.bottom, e, e);
                SelectObject(wp as HDC, ob);
                SelectObject(wp as HDC, op);
                DeleteObject(fill as HGDIOBJ);
                DeleteObject(pen as HGDIOBJ);
            }
            if !GetDlgItem(hwnd, ID_TAGS).is_null() {
                paint_tag_chips(wp as HDC, st, app);
            }
            1
        }
        WM_CONTEXTMENU => {
            // right-click on a pill: pick its colour (applies to the tag everywhere, at once)
            let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            if lp == -1 {
                GetCursorPos(&mut pt);
            }
            let mut cpt = pt;
            ScreenToClient(hwnd, &mut cpt);
            let hit = st.chips.borrow().iter().position(|(c, _)| cpt.x >= c.left && cpt.x < c.right && cpt.y >= c.top && cpt.y < c.bottom);
            let tag = hit.and_then(|i| st.tags.borrow().get(i).cloned());
            if let Some(tag) = tag {
                const BASE: u32 = 4000;
                let (menu, swatches) = app.color_menu(&tag, BASE);
                let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null()) as u32;
                DestroyMenu(menu);
                for b in swatches {
                    DeleteObject(b as HGDIOBJ);
                }
                if (BASE..=BASE + COLOR_AUTO).contains(&cmd) {
                    app.color_command(&tag, cmd - BASE);
                    InvalidateRect(hwnd, null(), 1);
                }
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            // outline the pill under the mouse (tag window only; Settings / About have no pills)
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let now = if msg == WM_MOUSELEAVE {
                -1
            } else {
                st.chips.borrow().iter().position(|(c, _)| x >= c.left && x < c.right && y >= c.top && y < c.bottom).map_or(-1, |i| i as isize)
            };
            let before = st.hover.replace(now);
            if before != now {
                let chips = st.chips.borrow();
                for i in [before, now] {
                    if let Some((c, _)) = usize::try_from(i).ok().and_then(|i| chips.get(i)) {
                        InvalidateRect(hwnd, c, 1);
                    }
                }
                if now >= 0 {
                    let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                }
            }
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            // a topic suggestion becomes a tag
            let topic = st.sugg.borrow().iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, t)| t.clone());
            if let Some(t) = topic {
                if st.tags.borrow().len() >= MAX_TAGS {
                    message_box(hwnd, &format!("A project can have at most {} tags.", MAX_TAGS), MB_OK | MB_ICONINFORMATION);
                } else {
                    let merged = clean_tags(st.tags.borrow().iter().map(|s| s.as_str()).chain(std::iter::once(t.as_str())));
                    *st.tags.borrow_mut() = merged;
                    tags_relayout(hwnd, st, app);
                }
                SetFocus(GetDlgItem(hwnd, ID_TAGS));
                return 0;
            }
            // the ✕ of a pill removes that tag
            let hit = st.chips.borrow().iter().position(|(_, xr)| x >= xr.left - 2 && x <= xr.right + 2 && y >= xr.top - 2 && y <= xr.bottom + 2);
            if let Some(i) = hit {
                st.tags.borrow_mut().remove(i);
                tags_relayout(hwnd, st, app);
                SetFocus(GetDlgItem(hwnd, ID_TAGS));
                return 0;
            }
            for (id, fr) in frames(app) {
                let edit = GetDlgItem(hwnd, id);
                if !edit.is_null() && x >= fr.left && x < fr.right && y >= fr.top && y < fr.bottom {
                    SetFocus(edit);
                }
            }
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLORDLG => {
            let id = GetDlgCtrlID(lp as HWND);
            SetTextColor(wp as HDC, if id == ID_NOTE { p.sub_fg } else if id == ID_LINK { p.link } else { p.fg });
            SetBkColor(wp as HDC, p.bg);
            if st.brush.get().is_null() {
                st.brush.set(CreateSolidBrush(p.bg));
            }
            st.brush.get() as LRESULT
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            SetTextColor(wp as HDC, p.fg);
            SetBkColor(wp as HDC, p.field);
            if st.field.get().is_null() {
                st.field.set(CreateSolidBrush(p.field));
            }
            st.field.get() as LRESULT
        }
        WM_SETCURSOR => {
            if GetDlgCtrlID(wp as HWND) == ID_LINK {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            if wp as HWND == hwnd {
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                let on_x = st.chips.borrow().iter().any(|(_, xr)| pt.x >= xr.left - 2 && pt.x <= xr.right + 2 && pt.y >= xr.top - 2 && pt.y <= xr.bottom + 2);
                let on_topic = st.sugg.borrow().iter().any(|(r, _)| pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom);
                if on_x || on_topic {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_COMMAND => {
            let id = loword(wp) as i32;
            if hiword(wp) == EN_SETFOCUS || hiword(wp) == EN_KILLFOCUS {
                if let Some((_, fr)) = frames(app).iter().find(|f| f.0 == id) {
                    InvalidateRect(hwnd, fr, 1);
                }
            }
            match id {
                // Enter key: with text in the box it adds the tags; in an empty box it saves
                ID_SAVE | 1 if !GetDlgItem(hwnd, ID_NEWTAG).is_null() && st.raw.get() => {
                    *st.tags.borrow_mut() = vec![text_of(GetDlgItem(hwnd, ID_NEWTAG))];
                    st.save.set(true);
                    st.done.set(true);
                }
                ID_SAVE | 1 if !GetDlgItem(hwnd, ID_NEWTAG).is_null() => {
                    let name = clean_tag(&text_of(GetDlgItem(hwnd, ID_NEWTAG)));
                    if name.is_empty() {
                        let custom = st.empty_msg.borrow().clone();
                        let msg = if custom.is_empty() { "Type the new name of the tag. (To take a tag off projects, use Edit tags.)".to_string() } else { custom };
                        message_box(hwnd, &msg, MB_OK | MB_ICONINFORMATION);
                        SetFocus(GetDlgItem(hwnd, ID_NEWTAG));
                        return 0;
                    }
                    *st.tags.borrow_mut() = vec![name];
                    st.save.set(true);
                    st.done.set(true);
                }
                ID_ADDTAG | 1 if !GetDlgItem(hwnd, ID_TAGS).is_null() && (id == ID_ADDTAG || !text_of(GetDlgItem(hwnd, ID_TAGS)).trim().is_empty()) => {
                    add_typed_tags(hwnd, st, app);
                }
                ID_SAVE | 1 if !GetDlgItem(hwnd, ID_TAGS).is_null() => {
                    // text still in the box (Enter not pressed) is kept too
                    if add_typed_tags(hwnd, st, app) {
                        st.save.set(true);
                        st.done.set(true);
                    }
                }
                ID_SAVE if !GetDlgItem(hwnd, ID_RULES).is_null() => {
                    if let Some(rules) = typed_rules(hwnd) {
                        let n = rules.len();
                        app.data.borrow_mut().settings.tag_rules = rules;
                        app.persist();
                        app.set_status(&format!("Saved {} tag rule{}. They tag projects you add or star-sync from now on.", n, if n == 1 { "" } else { "s" }));
                        st.save.set(true);
                        st.done.set(true);
                    }
                }
                ID_RULESAPPLY => {
                    let rules = match typed_rules(hwnd) {
                        Some(r) => r,
                        None => return 0,
                    };
                    if rules.is_empty() {
                        message_box(hwnd, "There are no rules yet. Write one per line, for example\nPort, Games: recomp*, native port", MB_OK | MB_ICONINFORMATION);
                        return 0;
                    }
                    let (plan, lines) = {
                        let d = app.data.borrow();
                        let plan = plan_rules(&d.projects, &rules);
                        let lines: Vec<String> = plan.iter().take(15).map(|(i, t)| format!("{}:  + {}", display_name(&d.projects[*i]), t.join(", + "))).collect();
                        (plan, lines)
                    };
                    if plan.is_empty() {
                        message_box(hwnd, "No project would get a new tag from these rules.", MB_OK | MB_ICONINFORMATION);
                        return 0;
                    }
                    let added: usize = plan.iter().map(|(_, t)| t.len()).sum();
                    let more = if plan.len() > 15 { format!("\n... and {} more", plan.len() - 15) } else { String::new() };
                    let text = format!(
                        "{} project{} would get {} new tag{}:\n\n{}{}\n\nApply them now? The rules are saved as well. No tag is removed.",
                        plan.len(), if plan.len() == 1 { "" } else { "s" }, added, if added == 1 { "" } else { "s" }, lines.join("\n"), more
                    );
                    if message_box(hwnd, &text, MB_YESNO | MB_ICONQUESTION) != IDYES {
                        return 0;
                    }
                    {
                        let mut d = app.data.borrow_mut();
                        let d = &mut *d;
                        for p in d.projects.iter_mut() {
                            apply_rules(p, &rules);
                        }
                        d.settings.tag_rules = rules;
                        // tab rules follow the new tags
                        let keys: Vec<String> = plan.iter().map(|(i, _)| project_key(&d.projects[*i])).collect();
                        apply_tab_rules(&mut d.projects, &d.settings.tabs, Some(&keys));
                    }
                    app.persist();
                    app.render();
                    app.set_status(&format!("Tag rules applied: {} new tag{} on {} project{}.", added, if added == 1 { "" } else { "s" }, plan.len(), if plan.len() == 1 { "" } else { "s" }));
                    st.save.set(true);
                    st.done.set(true);
                }
                ID_RULESBTN => show_rules(app, hwnd),
                ID_TAGSETBTN => show_tag_settings(app, hwnd, None),
                ID_STARSMODE => {
                    let menu = CreatePopupMenu();
                    let items = [
                        "Read only: only read your stars (Sync stars)",
                        "Two-way sync: adding a GitHub project stars it, removing one unstars it",
                    ];
                    for (i, text) in items.iter().enumerate() {
                        AppendMenuW(menu, MF_STRING | if (i == 1) == st.stars.get() { MF_CHECKED } else { 0 }, 4200 + i, w(text).as_ptr());
                    }
                    let mut rc: RECT = std::mem::zeroed();
                    GetWindowRect(GetDlgItem(hwnd, ID_STARSMODE), &mut rc);
                    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTALIGN, rc.right, rc.bottom, 0, hwnd, null()) as usize;
                    DestroyMenu(menu);
                    if cmd == 4200 || cmd == 4201 {
                        st.stars.set(cmd == 4201);
                        SetWindowTextW(GetDlgItem(hwnd, ID_STARSMODE), w(&format!("{}  \u{25BE}", STARS_MODES[st.stars.get() as usize])).as_ptr());
                    }
                }
                ID_STARFILL => {
                    let keys = unstarred_github(&app.data.borrow().projects);
                    if keys.is_empty() {
                        message_box(hwnd, "Every GitHub project in your list is already one of your stars.", MB_OK | MB_ICONINFORMATION);
                        return 0;
                    }
                    if app.token().is_empty() {
                        message_box(hwnd, "Starring needs a saved GitHub token with Account permissions > Starring: Read and write. Paste it above, press Save, then come back.", MB_OK | MB_ICONINFORMATION);
                        return 0;
                    }
                    let q = format!(
                        "Star {} on your GitHub account?\n\nThese are the GitHub projects you added by hand (Sync stars did not bring them in). Projects on other hosts are skipped. You can stop it from the bottom bar.",
                        plural(keys.len(), "GitHub project")
                    );
                    if message_box(hwnd, &q, MB_YESNO | MB_ICONQUESTION) == IDYES {
                        let targets = github_targets(&app.data.borrow().projects, &keys);
                        app.run_star_job(targets, true);
                    }
                }
                ID_TSLIST if hiword(wp) == LBN_DBLCLK as u32 => {
                    if let Some(tag) = tag_settings_pick(hwnd, st) {
                        let new = app.rename_tag_everywhere(&tag, hwnd);
                        fill_tag_settings(hwnd, st, app, Some(new.as_deref().unwrap_or(&tag)));
                    }
                }
                ID_TSRENAME => {
                    if let Some(tag) = tag_settings_pick(hwnd, st) {
                        let new = app.rename_tag_everywhere(&tag, hwnd);
                        fill_tag_settings(hwnd, st, app, Some(new.as_deref().unwrap_or(&tag)));
                        SetFocus(GetDlgItem(hwnd, ID_TSLIST));
                    }
                }
                ID_TSDELETE => {
                    if let Some(tag) = tag_settings_pick(hwnd, st) {
                        // the next tag down (or the last one) stays selected after a delete
                        let i = SendMessageW(GetDlgItem(hwnd, ID_TSLIST), LB_GETCURSEL, 0, 0).max(0) as usize;
                        if app.delete_tag_everywhere(&tag, hwnd) {
                            let tags = st.tags.borrow().clone();
                            let next = tags.get(i + 1).or_else(|| tags.get(i.saturating_sub(1))).cloned();
                            fill_tag_settings(hwnd, st, app, next.as_deref());
                        }
                        SetFocus(GetDlgItem(hwnd, ID_TSLIST));
                    }
                }
                ID_SAVE | 1 if !GetDlgItem(hwnd, ID_TOKEN).is_null() => {
                    let token = text_of(GetDlgItem(hwnd, ID_TOKEN)).trim().to_string();
                    let launch = SendMessageW(GetDlgItem(hwnd, ID_LAUNCH), BM_GETCHECK, 0, 0) as u32 == BST_CHECKED;
                    let topics_on = SendMessageW(GetDlgItem(hwnd, ID_TOPICS), BM_GETCHECK, 0, 0) as u32 == BST_CHECKED;
                    let tray_on = SendMessageW(GetDlgItem(hwnd, ID_TRAY), BM_GETCHECK, 0, 0) as u32 == BST_CHECKED;
                    let typed_user = text_of(GetDlgItem(hwnd, ID_USER));
                    let user = if typed_user.trim().is_empty() {
                        String::new()
                    } else {
                        match clean_user(&typed_user) {
                            Some(u) => u,
                            None => {
                                message_box(hwnd, "That does not look like a GitHub username (letters, digits and hyphens, at most 39 characters).", MB_OK | MB_ICONERROR);
                                SetFocus(GetDlgItem(hwnd, ID_USER));
                                return 0;
                            }
                        }
                    };
                    if st.stars.get() && token.is_empty() {
                        message_box(
                            hwnd,
                            "Two-way star sync needs a GitHub token that may change stars.\n\nCreate or edit a token on GitHub with Account permissions > Starring: Read and write, and paste it above.",
                            MB_OK | MB_ICONINFORMATION,
                        );
                        SetFocus(GetDlgItem(hwnd, ID_TOKEN));
                        return 0;
                    }
                    {
                        let mut d = app.data.borrow_mut();
                        d.settings.stars_two_way = st.stars.get();
                        d.settings.update_color = clean_update_color(UPDATE_COLOR_NAMES[st.upd.get()]).to_string();
                        d.settings.token = token.chars().take(200).collect();
                        d.settings.check_on_launch = launch;
                        d.settings.topics_as_tags = topics_on;
                        d.settings.github_user = user;
                        d.settings.check_every = st.interval.get();
                        d.settings.tray = tray_on;
                    }
                    app.persist();
                    app.update_tray();
                    app.render(); // the update highlight may have changed
                    app.set_status("Settings saved.");
                    st.save.set(true);
                    st.done.set(true);
                }
                ID_CANCEL | 2 | ID_CLOSE => st.done.set(true),
                1 => st.done.set(true), // Enter in About
                ID_ABOUT => show_about(app, hwnd),
                ID_UPDCOLOR => {
                    // menu of highlight colours, each with a swatch in this theme's shade
                    const BASE: u32 = 4100;
                    let menu = CreatePopupMenu();
                    let mut swatches = Vec::new();
                    for (i, name) in UPDATE_COLOR_NAMES.iter().enumerate() {
                        let text = if i == 0 { format!("{} (default)", name) } else { name.to_string() };
                        AppendMenuW(menu, MF_STRING | if i == st.upd.get() { MF_CHECKED } else { 0 }, (BASE + i as u32) as usize, w(&text).as_ptr());
                        let bmp = app.swatch_rgb(update_colors(app.dark.get(), i).0);
                        if !bmp.is_null() {
                            let mut mi: MENUITEMINFOW = std::mem::zeroed();
                            mi.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
                            mi.fMask = MIIM_BITMAP;
                            mi.hbmpItem = bmp;
                            SetMenuItemInfoW(menu, BASE + i as u32, 0, &mi);
                            swatches.push(bmp);
                        }
                    }
                    let mut rc: RECT = std::mem::zeroed();
                    GetWindowRect(GetDlgItem(hwnd, ID_UPDCOLOR), &mut rc);
                    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, rc.left, rc.bottom, 0, hwnd, null()) as u32;
                    DestroyMenu(menu);
                    for b in swatches {
                        DeleteObject(b as HGDIOBJ);
                    }
                    if cmd >= BASE && ((cmd - BASE) as usize) < UPDATE_COLOR_NAMES.len() {
                        st.upd.set((cmd - BASE) as usize);
                        let label = format!("{}  \u{25BE}", UPDATE_COLOR_NAMES[st.upd.get()]);
                        SetWindowTextW(GetDlgItem(hwnd, ID_UPDCOLOR), w(&label).as_ptr());
                    }
                }
                ID_INTERVAL => {
                    const BASE: u32 = 4300;
                    let menu = CreatePopupMenu();
                    for (i, h) in CHECK_INTERVALS.iter().enumerate() {
                        AppendMenuW(menu, MF_STRING | if *h == st.interval.get() { MF_CHECKED } else { 0 }, (BASE + i as u32) as usize, w(&interval_text(*h)).as_ptr());
                    }
                    let mut rc: RECT = std::mem::zeroed();
                    GetWindowRect(GetDlgItem(hwnd, ID_INTERVAL), &mut rc);
                    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTALIGN, rc.right, rc.bottom, 0, hwnd, null()) as u32;
                    DestroyMenu(menu);
                    if cmd >= BASE && ((cmd - BASE) as usize) < CHECK_INTERVALS.len() {
                        st.interval.set(CHECK_INTERVALS[(cmd - BASE) as usize]);
                        SetWindowTextW(GetDlgItem(hwnd, ID_INTERVAL), w(&format!("{}  \u{25BE}", interval_text(st.interval.get()))).as_ptr());
                    }
                }
                ID_NOTESOPEN => {
                    let url = st.url.borrow().clone();
                    if !url.is_empty() {
                        shell_open(&url);
                    }
                }
                ID_COPYVER => {
                    let t = format!("{} v{}", APP_NAME, APP_VERSION);
                    copy_to_clipboard(hwnd, &t);
                    app.set_status(&format!("Copied: {}", t));
                }
                ID_LINK => shell_open(REPO_URL),
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            st.done.set(true);
            0
        }
        WM_DESTROY => {
            for b in [st.brush.replace(null_mut()), st.field.replace(null_mut())] {
                if !b.is_null() {
                    DeleteObject(b as HGDIOBJ);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
