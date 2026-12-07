//! The main window: toolbar, list view, status bar, dark/light theme, DPI scaling.

mod draw;
mod files;
mod jobs;
mod side;
mod tabs;
mod tags;
mod tray;
pub use tags::tag_chip_colors;
use side::{mix, Side, G_NOTES, PANEL_W, SIDE_W};
use tabs::{M_MOVE_BASE, M_MOVE_NEW, M_MOVE_NONE};
use tags::suggest_sub;

use crate::dialogs;
use crate::http::WinHttpNet;
use crate::winutil::*;
use crate::APP;
use reporoost_core::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::GetFileAttributesW;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

// control ids
pub const ID_ENTRY: i32 = 101;
pub const ID_ADD: i32 = 102;
pub const ID_CHECK: i32 = 103;
pub const ID_SEEN: i32 = 104;
pub const ID_OPEN: i32 = 105;
pub const ID_REMOVE: i32 = 106;
pub const ID_SETTINGS: i32 = 107;
pub const ID_THEME: i32 = 108;
pub const ID_EXPORT: i32 = 109;
pub const ID_IMPORT: i32 = 110;
pub const ID_LIST: i32 = 111;
pub const ID_STATUS: i32 = 112;
pub const ID_LABEL: i32 = 113;
pub const ID_PENCIL: i32 = 114;
pub const ID_FLABEL: i32 = 115;
pub const ID_FILTER: i32 = 116;
pub const ID_FKIND: i32 = 117;
pub const ID_FCLEAR: i32 = 118;
pub const ID_FCOUNT: i32 = 119;
pub const ID_STARS: i32 = 120;
pub const ID_LASTSYNC: i32 = 121;
pub const ID_FMODE: i32 = 122;
pub const ID_SUGGEST: i32 = 123;
pub const ID_STOP: i32 = 124;
pub const ID_REPO: i32 = 125;
pub const ID_EDITTAGS: i32 = 126;
pub const ID_PNOTES: i32 = 127;
pub const ID_NOTES: i32 = 128;
const TIMER_PENCIL: usize = 77;
const TIMER_FILTER: usize = 78;
/// Moves the busy bar while a star list is read (its length is not known in advance).
const TIMER_PROGRESS: usize = 79;
/// Once a minute: is a scheduled check due? (Settings > Check for updates every ...)
const TIMER_AUTO: usize = 80;
/// Fires when the rate limit has reset: checks the projects a check could not reach.
const TIMER_RESUME: usize = 81;
const M_KIND: u32 = 300; // 301..=307 pick a status filter
const G_EDIT: u16 = 0xE70F;
// popup menu ids
const M_OPEN: u32 = 201;
const M_REPO: u32 = 202;
const M_SEEN: u32 = 203;
const M_RENAME: u32 = 204;
const M_RESET: u32 = 205;
const M_PRE: u32 = 206;
const M_REMOVE: u32 = 207;
const M_CHECKSEL: u32 = 209;
const M_FAV: u32 = 210;
const M_TAGS: u32 = 211;
const M_MERGE: u32 = 212;
const M_NOTDUP: u32 = 213;
const M_TAGSET: u32 = 214;
const M_NOTES: u32 = 215;
/// Show menu: "Search all tabs"
const M_ALLTABS: u32 = 399;
const M_COPY: u32 = 208;
// Show menu: "No tags", then one item per tag in use (M_TAGF + index)
const M_UNTAGGED: u32 = 999;
const M_TAGF: u32 = 1000;
// "+n more" menu of a Tags cell: M_CHIPMORE + tag index
const M_CHIPMORE: u32 = 3000;
// right-click on a pill
const M_PILL_SHOW: u32 = 3900;
const M_PILL_RENAME: u32 = 3901;
const M_PILL_DELETE: u32 = 3902;
// row menu > Remove tag: M_DELTAG + index into the tags of the selected projects
const M_DELTAG: u32 = 80000;
// colour menus: base + palette slot, base + COLOR_AUTO for "Automatic"
pub const COLOR_AUTO: u32 = 15;
const M_PILL_COLOR: u32 = 4000;
// row menu > Tag color > tag i > colour: M_TAGCOLOR + i * 16 + slot
const M_TAGCOLOR: u32 = 1_000_000;
/// At most this many suggestions are visible at once (the rest scroll).
const SUGGEST_ROWS: i32 = 8;
// private window messages
const WM_JOB: u32 = WM_APP + 1;
const WM_RELAYOUT: u32 = WM_APP + 2;
const WM_RENAMED: u32 = WM_APP + 3;
const WM_TRACKED: u32 = WM_APP + 4;
const WM_STARTUP: u32 = WM_APP + 5;
const WM_SUGGEST_CHECK: u32 = WM_APP + 6;
/// Mouse and balloon events of the notification-area icon (see ui/tray.rs).
const WM_TRAY: u32 = WM_APP + 7;

const COLS: [(&str, &str); 8] = [
    ("name", "Project"),
    ("repo", "Repository"),
    ("source", "Source"),
    ("release", "Current release"),
    ("published", "Published"),
    ("status", "Status"),
    ("checked", "Last checked"),
    ("tags", "Tags"),
];

// Segoe MDL2 Assets glyphs (present on Windows 10 and 11)
const G_REFRESH: u16 = 0xE72C;
const G_EYE: u16 = 0xE73A; // checkbox with a check mark (was an eye)
const G_OPEN: u16 = 0xE8A7;
const G_TRASH: u16 = 0xE74D;
const G_GEAR: u16 = 0xE713;
const G_PLUS: u16 = 0xE710;
const G_IMPORT: u16 = 0xE896;
const G_EXPORT: u16 = 0xE898;
const G_MOON: u16 = 0xE708;
const G_SUN: u16 = 0xE706;
const G_STAR: u16 = 0xE734;
const G_FILTER: u16 = 0xE71C;
const G_CLEAR: u16 = 0xE894;
const G_SEARCH: u16 = 0xE721;
const G_TAG: u16 = 0xE8EC;
const G_STOP: u16 = 0xE71A;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: u32,
    pub fg: u32,
    pub field: u32,
    pub sel_bg: u32,
    pub sel_fg: u32,
    pub btn_bg: u32,
    pub btn_active: u32,
    pub border: u32,
    pub update_bg: u32,
    pub update_fg: u32,
    pub error_fg: u32,
    pub none_fg: u32,
    pub sub_fg: u32,
    pub line: u32,
    pub link: u32,
    pub head_bg: u32,
    /// The sidebar (deep navy): background, text, muted text, the row of the tab shown, tag chips.
    pub chrome: u32,
    pub chrome_fg: u32,
    pub chrome_muted: u32,
    pub chrome_sel: u32,
    pub chrome_chip: u32,
    /// Marigold: "New releases", update counts, the stripe on rows with an update, progress.
    pub accent: u32,
    pub accent_fg: u32,
    /// Magenta: the new version of a project.
    pub badge: u32,
    pub badge_fg: u32,
    /// Filled buttons (Check for updates, Mark as seen).
    pub primary: u32,
    pub primary_fg: u32,
    /// Outline of the selected row; focus ring of the text boxes.
    pub sel_line: u32,
}

/// The colours: deep navy sidebar, marigold highlights, magenta for new versions (see the design
/// canvas, "Deep navy & Marigold"). Dark mode keeps the same accents on darker surfaces.
pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: hex(0x12161f), fg: hex(0xe8eaf0), field: hex(0x1a1f2b), sel_bg: hex(0x2a3a5c), sel_fg: hex(0xffffff),
            btn_bg: hex(0x232a3a), btn_active: hex(0x2e3649), border: hex(0x353e52), update_bg: hex(0x1a2a44),
            update_fg: hex(0xd6e6ff), error_fg: hex(0xff8a80), none_fg: hex(0x8a93a8), sub_fg: hex(0x9aa3b8),
            line: hex(0x2a3142), link: hex(0x8ab8ff), head_bg: hex(0x1f2533),
            chrome: hex(0x0a1020), chrome_fg: hex(0xffffff), chrome_muted: hex(0x8f99b3), chrome_sel: hex(0x1b2540),
            chrome_chip: hex(0x222c48), accent: hex(0xffb627), accent_fg: hex(0x1b1b1f), badge: hex(0xe0457f),
            badge_fg: hex(0xffffff), primary: hex(0xffb627), primary_fg: hex(0x1b1b1f), sel_line: hex(0xffb627),
        }
    } else {
        Palette {
            bg: hex(0xf5f6f9), fg: hex(0x141a26), field: hex(0xffffff), sel_bg: hex(0xdde6f4), sel_fg: hex(0x141a26),
            btn_bg: hex(0xffffff), btn_active: hex(0xeceef3), border: hex(0xd1d3d8), update_bg: hex(0xedf4fd),
            update_fg: hex(0x141a26), error_fg: hex(0xb00020), none_fg: hex(0x7a7f8a), sub_fg: hex(0x646a76),
            line: hex(0xe3e5ea), link: hex(0xa5144d), head_bg: hex(0xf7f8fa),
            chrome: hex(0x0f1a33), chrome_fg: hex(0xffffff), chrome_muted: hex(0xa4a9b5), chrome_sel: hex(0x2b3448),
            chrome_chip: hex(0x343c50), accent: hex(0xffb627), accent_fg: hex(0x1b1b1f), badge: hex(0xc2185b),
            badge_fg: hex(0xffffff), primary: hex(0x0f1a33), primary_fg: hex(0xffffff), sel_line: hex(0x0f1a33),
        }
    }
}

/// (background, text) of a row with an update, for highlight `i` (see UPDATE_COLOR_NAMES). Soft
/// tints, so the row text stays easy to read; separate shades for dark and light mode. Every row
/// with an update also gets a marigold stripe on its left edge.
pub fn update_colors(dark: bool, i: usize) -> (u32, u32) {
    const N: usize = UPDATE_COLOR_NAMES.len();
    const DARK: [(u32, u32); N] = [
        (0x1a2a44, 0xd6e6ff), // sky (the default)
        (0x1e4a2c, 0xc8f5d2), // green
        (0x4d4210, 0xffe9a6), // yellow
        (0x1d3b5e, 0xcfe3ff), // blue
        (0x16484a, 0xc4f1ec), // teal
        (0x3a2c5c, 0xe2d6ff), // purple
        (0x57203f, 0xffd3ec), // pink
        (0x5a3214, 0xffd9bd), // orange
        (0x5a1f26, 0xffd0d6), // red
        (0x3f4248, 0xf0f1f3), // grey
    ];
    const LIGHT: [(u32, u32); N] = [
        (0xedf4fd, 0x141a26),
        (0xd8f5dd, 0x141a26),
        (0xfff3cd, 0x141a26),
        (0xdbeafe, 0x141a26),
        (0xd3f3ef, 0x141a26),
        (0xebe3fb, 0x141a26),
        (0xfbe0ef, 0x141a26),
        (0xfde4d0, 0x141a26),
        (0xfbdcdf, 0x141a26),
        (0xe6e8eb, 0x141a26),
    ];
    let (bg, fg) = if dark { DARK[i % N] } else { LIGHT[i % N] };
    (hex(bg), hex(fg))
}

/// Row height of the list at 96 DPI (room for the tag pills).
const ROW_H: i32 = 32;

#[derive(Clone, Copy)]
struct Ctl {
    label: HWND,
    entry: HWND,
    flabel: HWND,
    filter: HWND,
    fcount: HWND,
    list: HWND,
    header: HWND,
    status: HWND,
    tip: HWND,
    last_sync: HWND,
}

#[derive(Clone, Copy)]
pub struct Fonts {
    pub ui: HFONT,
    pub bold: HFONT,
    pub icon: HFONT,
    /// The tab's name above the list; the project's name in the details panel; small caps labels.
    pub title: HFONT,
    pub name: HFONT,
    pub small: HFONT,
}

#[derive(Clone, Copy)]
struct Brushes {
    bg: HBRUSH,
    field: HBRUSH,
}

pub enum Job {
    Added(Result<(RepoInfo, Option<Release>), String>),
    /// `full`: every project was checked to the end (counts as a sync). `stopped`: the Stop button.
    /// `unchecked`: keys not reached (stopped or rate-limited); `reset`: when the limit resets (Unix
    /// seconds). `batched` projects were answered by `batches` GraphQL requests, `cached` answers
    /// were unchanged since the last check (ETag).
    Checked {
        results: Vec<(String, Option<Release>, Option<String>)>,
        rate: Option<i64>,
        reset: Option<i64>,
        limit: Option<String>,
        unchecked: Vec<String>,
        full: bool,
        stopped: bool,
        batched: usize,
        batches: usize,
        cached: usize,
    },
    /// The release notes of `name` were read (Right-click > Release notes).
    Notes { name: String, result: Result<ReleaseNotes, String> },
    /// The release notes for the details panel: project key, release id, the notes.
    PanelNotes { key: String, id: String, result: Result<ReleaseNotes, String> },
    Stars { who: String, result: Result<Vec<RepoInfo>, String>, stopped: bool },
    /// An update check is about to check `current`; `finished` is the project it just checked.
    Progress { progress: CheckProgress, current: String, finished: Option<String> },
    /// The starred list is about to read page `page` (`so_far` repositories read).
    StarPage { who: String, page: usize, so_far: usize },
    /// Starring (`star`) or unstarring projects on GitHub (two-way star sync) has got this far.
    Working { done: usize, total: usize, text: String },
    /// Starring or unstarring finished: the keys that worked, and (owner/repo, reason) for the rest.
    Starred { star: bool, ok: Vec<String>, failed: Vec<(String, String)>, stopped: bool },
}

/// What the progress bar in the bottom bar shows.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Prog {
    Off,
    /// Busy, length unknown (reading the starred list): a moving segment.
    Busy,
    /// `done` of `total`.
    Part(usize, usize),
}

pub struct App {
    pub hinst: HINSTANCE,
    pub hwnd: Cell<HWND>,
    ctl: Cell<Ctl>,
    pub data: RefCell<Data>,
    view: RefCell<Vec<usize>>,
    pub dark: Cell<bool>,
    pub dpi: Cell<u32>,
    pub fonts: Cell<Fonts>,
    brushes: Cell<Brushes>,
    busy: Cell<bool>,
    suppress: Cell<bool>,
    col_base: RefCell<Vec<i32>>, // preferred widths at 96 DPI
    net: Arc<WinHttpNet>,
    data_path: PathBuf,
    /// The ETag cache's file, next to projects.json.
    cache_path: PathBuf,
    /// The running check was started by the schedule or a resume (it may notify).
    auto_check: Cell<bool>,
    /// Unix time a scheduled check last started (so a check that cannot finish is not retried
    /// every minute).
    last_auto: Cell<i64>,
    /// The notification-area icon is shown; the window is closing for real (Exit).
    tray_on: Cell<bool>,
    quitting: Cell<bool>,
    /// "RepoRoost keeps running here" was said this session.
    tray_hint: Cell<bool>,
    /// The message Explorer broadcasts when it restarts (the icon must be added again).
    taskbar_created: Cell<u32>,
    sort_col: RefCell<String>,
    sort_asc: Cell<bool>,
    tip_text: RefCell<Vec<u16>>,
    pending_rename: RefCell<Option<(String, String)>>,
    status_text: RefCell<String>,
    pencil: Cell<HWND>,
    pencil_row: Cell<isize>,
    entry_frame: Cell<RECT>,
    /// Launch refresh in progress: a star sync is running and a full update check follows it.
    startup_chain: Cell<bool>,
    filter_frame: Cell<RECT>,
    filter_kind: RefCell<String>,
    /// A 1-pixel-wide image list whose height sets the list's row height.
    row_images: Cell<HIMAGELIST>,
    /// The search box searches tags only (comma-separated) instead of names, repositories and tags.
    tags_mode: Cell<bool>,
    /// Drop-down list of tags under the search box (tags-only mode) and the tags it shows.
    suggest: Cell<HWND>,
    suggest_items: RefCell<Vec<(String, usize)>>,
    /// Set while the program itself changes the search text (no suggestions for that).
    setting_filter: Cell<bool>,
    /// The tag pill under the mouse in the list (row, tag index), and the hovered suggestion (-1 none).
    chip_hover: Cell<Option<(usize, usize)>>,
    suggest_hover: Cell<isize>,
    /// Measured from the UI font: (first, last) ink row of a capital letter, and the line height.
    cap_box: Cell<(i32, i32)>,
    line_h: Cell<i32>,
    /// The filter (search text, Show value, tags-only) that the status bar is describing, if it is
    /// describing one; when the filter changes, that message is out of date and is replaced.
    filter_note: RefCell<Option<(String, String, bool)>>,
    /// projects.json needs a newer version (its `min_version`): nothing is saved, so nothing in it
    /// is lost.
    read_only: Cell<bool>,
    /// The saved token could not be decrypted (another Windows account or PC). Its encrypted form
    /// is kept in the file until a token is entered or cleared in Settings.
    pub token_lost: Cell<bool>,
    /// The token that `settings.token_protected` holds, so it is only encrypted again when it changes.
    protected_for: RefCell<String>,
    /// The file had the token in plain text (older version): saved once at startup, encrypted.
    migrate_token: Cell<bool>,
    /// The progress bar in the bottom bar, where it is drawn, and the phase of the busy animation.
    progress: Cell<Prog>,
    progress_rect: Cell<RECT>,
    anim: Cell<u32>,
    /// Set by the Stop button; the running check or star sync looks at it between requests.
    cancel: RefCell<Option<Arc<std::sync::atomic::AtomicBool>>>,
    /// Keys of the projects the running check has not reached yet (their Status reads "Checking...").
    checking: RefCell<std::collections::HashSet<String>>,
    /// The taskbar button's progress (created the first time it is needed).
    taskbar: RefCell<Option<Taskbar>>,
    taskbar_tried: Cell<bool>,
    /// The mouse is over the Stop button (drawn red then).
    stop_hot: Cell<bool>,
    /// The sidebar (see ui/side.rs): where it is, its rows, the row under the mouse (-1 none), where
    /// the tag chips start (0 = no room for them) and where the last-check text goes.
    side_rect: Cell<RECT>,
    side_items: RefCell<Vec<(Side, RECT)>>,
    side_hover: Cell<isize>,
    side_tags_top: Cell<i32>,
    side_info_top: Cell<i32>,
    /// "New releases" is shown: every project with an update, from every tab.
    all_new: Cell<bool>,
    /// The title above the list, the card around the list, the details panel (shown when the
    /// window is wide enough).
    head_rect: Cell<RECT>,
    list_card: Cell<RECT>,
    panel_rect: Cell<RECT>,
    panel_on: Cell<bool>,
    /// The release notes box in the panel; notes read so far (project key -> (release id, text));
    /// the project whose notes are being read.
    notes_edit: Cell<HWND>,
    notes_cache: RefCell<std::collections::HashMap<String, (String, String)>>,
    notes_loading: RefCell<String>,
    /// The app icon at sidebar size.
    brand_icon: Cell<HICON>,
}

fn null_ctl() -> Ctl {
    Ctl { label: null_mut(), entry: null_mut(), flabel: null_mut(), filter: null_mut(), fcount: null_mut(), list: null_mut(), header: null_mut(), status: null_mut(), tip: null_mut(), last_sync: null_mut() }
}

fn data_file() -> PathBuf {
    let exe_dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| PathBuf::from("."));
    // Portable first: next to the exe. If that folder is read-only, use %APPDATA%.
    let probe = exe_dir.join(format!(".write_test_{}", std::process::id()));
    if std::fs::write(&probe, b"x").is_ok() {
        let _ = std::fs::remove_file(&probe);
        return exe_dir.join("projects.json");
    }
    if let Some(appdata) = std::env::var_os("APPDATA") {
        // the folder name from before the rename to RepoRoost, so existing data is found
        let d = PathBuf::from(appdata).join("GitHubReleaseTracker");
        if std::fs::create_dir_all(&d).is_ok() {
            return d.join("projects.json");
        }
    }
    exe_dir.join("projects.json")
}

fn load_data(path: &PathBuf) -> Data {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_data(&text).unwrap_or_else(|| {
            let mut bak = path.clone().into_os_string();
            bak.push(".bak");
            let _ = std::fs::rename(path, PathBuf::from(bak));
            Data::default()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
        Err(_) => {
            let mut bak = path.clone().into_os_string();
            bak.push(".bak");
            let _ = std::fs::rename(path, PathBuf::from(bak));
            Data::default()
        }
    }
}

fn write_atomic(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text.as_bytes())?;
    std::fs::rename(&tmp, path)
}

fn system_dark() -> bool {
    use windows_sys::Win32::System::Registry::*;
    unsafe {
        let mut v: u32 = 1;
        let mut sz = 4u32;
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            w("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(),
            w("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut v as *mut u32 as *mut c_void,
            &mut sz,
        );
        r == 0 && v == 0
    }
}

pub fn make_font(face: &str, pt: i32, weight: i32, dpi: u32) -> HFONT {
    unsafe { CreateFontW(-(pt * dpi as i32 / 72), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, w(face).as_ptr()) }
}

impl App {
    pub fn new(hinst: HINSTANCE) -> App {
        let data_path = data_file();
        let mut data = load_data(&data_path);
        let read_only = !can_save(&data.file_min_version, DATA_FORMAT_VERSION);
        // the token: encrypted in the file (DPAPI), or in plain text from an older version
        let plain_in_file = !data.settings.token.trim().is_empty();
        let (mut token_lost, mut protected_for) = (false, String::new());
        if !data.settings.token_protected.is_empty() {
            match unprotect_token(&data.settings.token_protected) {
                Some(t) => {
                    data.settings.token = t.clone();
                    protected_for = t;
                }
                None => token_lost = !plain_in_file,
            }
        }
        let dark = match data.settings.theme.as_str() {
            "dark" => true,
            "light" => false,
            _ => system_dark(),
        };
        let sort_col = data.settings.sort_col.clone();
        let sort_asc = data.settings.sort_asc;
        let cache_path = data_path.with_file_name("reporoost-cache.json");
        let mut net = WinHttpNet::new();
        net.load_cache(&cache_path);
        App {
            hinst,
            hwnd: Cell::new(null_mut()),
            ctl: Cell::new(null_ctl()),
            data: RefCell::new(data),
            view: RefCell::new(Vec::new()),
            dark: Cell::new(dark),
            dpi: Cell::new(96),
            fonts: Cell::new(Fonts { ui: null_mut(), bold: null_mut(), icon: null_mut(), title: null_mut(), name: null_mut(), small: null_mut() }),
            brushes: Cell::new(Brushes { bg: null_mut(), field: null_mut() }),
            busy: Cell::new(false),
            suppress: Cell::new(false),
            col_base: RefCell::new(COL_BASE.to_vec()),
            net: Arc::new(net),
            data_path,
            cache_path,
            auto_check: Cell::new(false),
            last_auto: Cell::new(0),
            tray_on: Cell::new(false),
            quitting: Cell::new(false),
            tray_hint: Cell::new(false),
            taskbar_created: Cell::new(0),
            sort_col: RefCell::new(sort_col),
            sort_asc: Cell::new(sort_asc),
            tip_text: RefCell::new(w("")),
            pending_rename: RefCell::new(None),
            status_text: RefCell::new(String::new()),
            pencil: Cell::new(null_mut()),
            pencil_row: Cell::new(-1),
            entry_frame: Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
            startup_chain: Cell::new(false),
            filter_frame: Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
            filter_kind: RefCell::new("all".to_string()),
            row_images: Cell::new(0),
            tags_mode: Cell::new(false),
            suggest: Cell::new(null_mut()),
            suggest_items: RefCell::new(Vec::new()),
            setting_filter: Cell::new(false),
            chip_hover: Cell::new(None),
            suggest_hover: Cell::new(-1),
            cap_box: Cell::new((3, 11)),
            line_h: Cell::new(15),
            filter_note: RefCell::new(None),
            read_only: Cell::new(read_only),
            token_lost: Cell::new(token_lost),
            protected_for: RefCell::new(protected_for),
            migrate_token: Cell::new(plain_in_file),
            progress: Cell::new(Prog::Off),
            progress_rect: Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
            anim: Cell::new(0),
            cancel: RefCell::new(None),
            checking: RefCell::new(Default::default()),
            taskbar: RefCell::new(None),
            taskbar_tried: Cell::new(false),
            stop_hot: Cell::new(false),
            side_rect: Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
            side_items: RefCell::new(Vec::new()),
            side_hover: Cell::new(-1),
            side_tags_top: Cell::new(0),
            side_info_top: Cell::new(0),
            all_new: Cell::new(false),
            head_rect: Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
            list_card: Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
            panel_rect: Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
            panel_on: Cell::new(false),
            notes_edit: Cell::new(null_mut()),
            notes_cache: RefCell::new(Default::default()),
            notes_loading: RefCell::new(String::new()),
            brand_icon: Cell::new(null_mut()),
        }
    }

    /// Once the window is up: tell about a file this version may not save or a token that could
    /// not be decrypted, and encrypt a token an older version left in plain text.
    fn after_load(&self) {
        let hwnd = self.hwnd.get();
        if self.read_only.get() {
            let need = self.data.borrow().file_min_version.clone();
            unsafe { SetWindowTextW(hwnd, w(&format!("{} (read-only)", APP_NAME)).as_ptr()) };
            message_box(
                hwnd,
                &format!(
                    "projects.json was saved by a newer version of {} (it uses file format {}; this version {} reads up to {}).\n\nTo keep everything in it safe, this version will not save any changes. Please use the newer version.",
                    APP_NAME, need, APP_VERSION, DATA_FORMAT_VERSION
                ),
                MB_OK | MB_ICONWARNING,
            );
            return;
        }
        if self.migrate_token.replace(false) {
            self.persist();
            if !self.token_lost.get() && !self.data.borrow().settings.token_protected.is_empty() {
                self.set_status("Your GitHub token is now stored encrypted for your Windows account.");
            }
        }
        if self.token_lost.get() {
            message_box(
                hwnd,
                "The saved GitHub token could not be decrypted. It is encrypted for the Windows account (and PC) that saved it.\n\nThe app works without it. To use a token here, enter it again in Settings.",
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }

    /// Encrypt the token into `settings.token_protected` (only when it changed). Returns false if
    /// Windows could not encrypt it (then it is not saved at all).
    fn seal_token(&self) -> bool {
        let mut d = match self.data.try_borrow_mut() {
            Ok(d) => d,
            Err(_) => return true, // a caller is reading the data; the stored form is still current
        };
        let token = d.settings.token.trim().to_string();
        if token.is_empty() {
            if !self.token_lost.get() {
                d.settings.token_protected.clear();
            }
            self.protected_for.borrow_mut().clear();
            return true;
        }
        if *self.protected_for.borrow() == token && !d.settings.token_protected.is_empty() {
            return true;
        }
        match protect_token(&token) {
            Some(blob) => {
                d.settings.token_protected = blob;
                *self.protected_for.borrow_mut() = token;
                self.token_lost.set(false);
                true
            }
            None => {
                d.settings.token_protected.clear();
                self.protected_for.borrow_mut().clear();
                false
            }
        }
    }

    pub fn pal(&self) -> Palette {
        let mut p = palette(self.dark.get());
        // rows with an update use the highlight chosen in Settings (Green by default)
        let i = self.data.try_borrow().map_or(0, |d| update_color_index(&d.settings.update_color));
        (p.update_bg, p.update_fg) = update_colors(self.dark.get(), i);
        p
    }

    pub fn s(&self, v: i32) -> i32 {
        v * self.dpi.get() as i32 / 96
    }

    // ------------------------------------------------------------------ window
    pub fn create_main_window(&self) -> bool {
        unsafe {
            let class = w("GRT_MainWindow");
            let icon = LoadIconW(self.hinst, 1 as *const u16);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0, // no CS_HREDRAW/CS_VREDRAW: controls are laid out by hand, a full repaint per resize step is wasted work
                lpfnWndProc: Some(main_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: self.hinst,
                hIcon: icon,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: null_mut(),
                lpszMenuName: null(),
                lpszClassName: class.as_ptr(),
                hIconSm: icon,
            };
            RegisterClassExW(&wc);
            let title = format!("{} v{}", APP_NAME, APP_VERSION);
            let hwnd = CreateWindowExW(
                0, class.as_ptr(), w(&title).as_ptr(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
                CW_USEDEFAULT, CW_USEDEFAULT, 1260, 600, null_mut(), null_mut(), self.hinst, null(),
            );
            if hwnd.is_null() {
                return false;
            }
            // Start size: wide enough for every column, never bigger than the screen; centered.
            let dpi = self.dpi.get() as i32;
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let mut rc = RECT { left: 0, top: 0, right: 1440 * dpi / 96, bottom: 820 * dpi / 96 };
            AdjustWindowRectExForDpi(&mut rc, WS_OVERLAPPEDWINDOW, 0, 0, dpi as u32);
            let (mut ww, mut wh) = (rc.right - rc.left, rc.bottom - rc.top);
            ww = ww.min(sw - 40);
            wh = wh.min(sh - 80);
            let (mut px, mut py) = (((sw - ww) / 2).max(0), ((sh - wh) / 3).max(0));
            let mut maximize = false;
            let saved = self.data.borrow().settings.window;
            if let Some(win) = saved {
                // Last size / position / maximized state; a monitor that is gone drops the position.
                let (mw, mh) = self.min_track();
                let (fx, fy, fw, fh) = fit_window(&win, &monitor_areas(), mw, mh, dpi as f64 / 96.0);
                ww = fw;
                wh = fh;
                if let (Some(x), Some(y)) = (fx, fy) {
                    px = x;
                    py = y;
                }
                maximize = win.maximized;
            }
            SetWindowPos(hwnd, null_mut(), px, py, ww, wh, SWP_NOZORDER);
            ShowWindow(hwnd, if maximize { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL });
            UpdateWindow(hwnd);
            PostMessageW(hwnd, WM_STARTUP, 0, 0);
            true
        }
    }

    /// Remember size, position and maximized state for the next start (called when the window closes).
    fn save_window_state(&self) {
        unsafe {
            let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
            wp.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(self.hwnd.get(), &mut wp) == 0 {
                return;
            }
            // rcNormalPosition is in work-area coordinates (the taskbar shifts the origin of the
            // primary monitor); convert to screen coordinates.
            let mut wa: RECT = std::mem::zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut std::ffi::c_void, 0);
            let r = wp.rcNormalPosition;
            let maximized = wp.showCmd == SW_SHOWMAXIMIZED as u32 || (wp.showCmd == SW_SHOWMINIMIZED as u32 && wp.flags & WPF_RESTORETOMAXIMIZED != 0);
            let scale = self.dpi.get() as f64 / 96.0;
            let ws = WindowState {
                x: r.left + wa.left,
                y: r.top + wa.top,
                w: ((r.right - r.left) as f64 / scale).round() as i32,
                h: ((r.bottom - r.top) as f64 / scale).round() as i32,
                maximized,
            };
            if ws.w >= 100 && ws.h >= 100 && ws.x.abs() <= 100_000 && ws.y.abs() <= 100_000 {
                self.data.borrow_mut().settings.window = Some(ws);
                self.persist();
            }
        }
    }

    pub fn pre_translate(&self, msg: &MSG) -> bool {
        unsafe {
            let main = self.hwnd.get();
            if main.is_null() {
                return false;
            }
            let ctl = self.ctl.get();
            let focus = GetFocus();
            // The rename box lives inside the list view: it must get Enter/Esc itself.
            if !focus.is_null() && GetParent(focus) == ctl.list {
                return false;
            }
            if msg.hwnd == main || IsChild(main, msg.hwnd) != 0 {
                if msg.message == WM_KEYDOWN && focus == ctl.filter && self.suggestions_visible() && self.suggest_key(msg.wParam) {
                    return true;
                }
                if msg.message == WM_KEYDOWN && msg.wParam == VK_TAB as usize && GetKeyState(VK_CONTROL as i32) < 0 {
                    self.cycle_tab(GetKeyState(VK_SHIFT as i32) < 0);
                    return true;
                }
                if msg.message == WM_KEYDOWN && msg.wParam == 'F' as usize && GetKeyState(VK_CONTROL as i32) < 0 {
                    SetFocus(ctl.filter);
                    SendMessageW(ctl.filter, EM_SETSEL, 0, -1);
                    return true;
                }
                return IsDialogMessageW(main, msg) != 0;
            }
            false
        }
    }

    fn on_create(&self, hwnd: HWND) {
        unsafe {
            self.hwnd.set(hwnd);
            let d = GetDpiForWindow(hwnd);
            self.dpi.set(if d == 0 { 96 } else { d });
            self.make_fonts();
            let hi = self.hinst;
            let mk = |class: &str, text: &str, style: u32, ex: u32, id: i32| -> HWND {
                CreateWindowExW(ex, w(class).as_ptr(), w(text).as_ptr(), WS_CHILD | WS_VISIBLE | style, 0, 0, 10, 10, hwnd, id as usize as HMENU, hi, null())
            };
            let label = mk("STATIC", "Project (repo URL or owner/repo):", SS_LEFT as u32 | SS_CENTERIMAGE as u32, 0, ID_LABEL);
            let entry = mk("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, ID_ENTRY);
            let flabel = mk("STATIC", "Filter:", SS_LEFT as u32 | SS_CENTERIMAGE as u32, 0, ID_FLABEL);
            let filter = mk("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, 0, ID_FILTER);
            let fcount = mk("STATIC", "", 0x2u32 /* SS_RIGHT */ | SS_CENTERIMAGE as u32, 0, ID_FCOUNT);
            for (id, glyph, text) in BUTTONS {
                let _ = glyph;
                mk("BUTTON", text, WS_TABSTOP | BS_OWNERDRAW as u32, 0, id);
            }
            ShowWindow(GetDlgItem(hwnd, ID_STOP), SW_HIDE); // only while a check or star sync runs
            ShowWindow(label, SW_HIDE); // the boxes say what they are for (cue banners)
            ShowWindow(flabel, SW_HIDE);
            const EM_SETCUEBANNER: u32 = 0x1501;
            SendMessageW(entry, EM_SETCUEBANNER, 1, w("Add a project: owner/repo or URL").as_ptr() as isize);
            SendMessageW(filter, EM_SETCUEBANNER, 1, w("Search projects, repositories, tags (Ctrl+F)").as_ptr() as isize);
            // the release notes in the details panel: read-only, scrolls, no frame (the panel is the frame)
            let notes = mk("EDIT", "", WS_VSCROLL | ES_MULTILINE as u32 | ES_READONLY as u32 | ES_AUTOVSCROLL as u32, 0, ID_NOTES);
            ShowWindow(notes, SW_HIDE);
            self.notes_edit.set(notes);
            let isz = self.s(24);
            self.brand_icon.set(LoadImageW(self.hinst, 1 as *const u16, IMAGE_ICON, isz, isz, 0) as HICON);
            windows_sys::Win32::UI::Shell::SetWindowSubclass(GetDlgItem(hwnd, ID_STOP), Some(stop_sub), 4, 0);
            let list = mk(
                "SysListView32", "",
                WS_TABSTOP | WS_CLIPSIBLINGS | LVS_REPORT as u32 | LVS_OWNERDATA as u32 | LVS_SHOWSELALWAYS as u32 | LVS_EDITLABELS as u32,
                0, ID_LIST,
            );
            let status = mk("STATIC", "Add a project to get started.", SS_LEFT as u32 | SS_CENTERIMAGE as u32 | SS_NOTIFY as u32 | SS_ENDELLIPSIS as u32, 0, ID_STATUS);
            let last_sync = mk("STATIC", "", 0x2 /* SS_RIGHT */ | SS_CENTERIMAGE as u32, 0, ID_LASTSYNC);
            ShowWindow(last_sync, SW_HIDE); // the sidebar shows the last check
            let tip = CreateWindowExW(
                WS_EX_TOPMOST, w("tooltips_class32").as_ptr(), null(), WS_POPUP | TTS_NOPREFIX | TTS_ALWAYSTIP,
                CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, hwnd, null_mut(), hi, null(),
            );
            SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP) as isize);
            let header = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
            self.ctl.set(Ctl { label, entry, flabel, filter, fcount, list, header, status, tip, last_sync });
            for (i, (_, title)) in COLS.iter().enumerate() {
                let mut text = w(title);
                let mut col: LVCOLUMNW = std::mem::zeroed();
                col.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT;
                col.fmt = LVCFMT_LEFT;
                col.cx = self.s(COL_BASE[i]);
                col.pszText = text.as_mut_ptr();
                SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const LVCOLUMNW as isize);
            }
            SendMessageW(entry, EM_SETLIMIT, 300, 0);
            SendMessageW(filter, EM_SETLIMIT, 300, 0);
            // tag suggestions: an owner-drawn list box that floats over the project list, hidden until needed
            let suggest = mk(
                "LISTBOX", "",
                WS_BORDER | WS_VSCROLL | WS_CLIPSIBLINGS | (LBS_NOTIFY | LBS_OWNERDRAWFIXED | LBS_NOINTEGRALHEIGHT) as u32,
                0, ID_SUGGEST,
            );
            ShowWindow(suggest, SW_HIDE);
            self.suggest.set(suggest);
            windows_sys::Win32::UI::Shell::SetWindowSubclass(suggest, Some(suggest_sub), 3, 0);
            // hover pencil (rename): a small owner-drawn button that floats over the list
            let pencil = mk("BUTTON", "", BS_OWNERDRAW as u32 | WS_CLIPSIBLINGS, 0, ID_PENCIL);
            ShowWindow(pencil, SW_HIDE);
            self.pencil.set(pencil);
            windows_sys::Win32::UI::Shell::SetWindowSubclass(list, Some(list_sub), 1, 0);
            windows_sys::Win32::UI::Shell::SetWindowSubclass(header, Some(header_sub), 2, 0);
            self.apply_fonts();
            self.apply_theme();
            let remembered = self.data.borrow().settings.search_tags;
            self.set_search_mode(remembered, false);
            self.update_last_sync();
            self.update_headings();
            self.render();
            self.layout();
        }
    }

    fn make_fonts(&self) {
        let dpi = self.dpi.get();
        let old = self.fonts.get();
        self.fonts.set(Fonts {
            ui: make_font("Segoe UI", 9, 400, dpi),
            bold: make_font("Segoe UI", 9, 700, dpi),
            icon: make_font("Segoe MDL2 Assets", 10, 400, dpi),
            title: make_font("Segoe UI Semibold", 16, 600, dpi),
            name: make_font("Segoe UI Semibold", 12, 600, dpi),
            small: make_font("Segoe UI", 7, 700, dpi),
        });
        unsafe {
            for f in [old.ui, old.bold, old.icon, old.title, old.name, old.small] {
                if !f.is_null() {
                    DeleteObject(f as HGDIOBJ);
                }
            }
        }
    }

    fn apply_fonts(&self) {
        unsafe {
            let (f, c) = (self.fonts.get(), self.ctl.get());
            for h in [c.label, c.entry, c.flabel, c.filter, c.fcount, c.list, c.status, c.last_sync, self.notes_edit.get()] {
                SendMessageW(h, WM_SETFONT, f.ui as usize, 1);
            }
            // The list view hands its font to the header; set the bold one afterwards.
            SendMessageW(c.header, WM_SETFONT, f.bold as usize, 1);
        }
        self.set_row_height();
        self.measure_caps();
        unsafe {
            let sg = self.suggest.get();
            if !sg.is_null() {
                SendMessageW(sg, LB_SETITEMHEIGHT, 0, self.s(ROW_H) as isize);
            }
        }
        self.refresh_list_layout();
    }

    /// Taller rows than the font alone gives, so the tag pills have room. A report-view list takes
    /// its row height from its small image list; a 1-pixel-wide one changes nothing else.
    fn set_row_height(&self) {
        unsafe {
            let c = self.ctl.get();
            let il = ImageList_Create(1, self.s(ROW_H), ILC_COLOR32, 1, 0);
            if il == 0 {
                return;
            }
            SendMessageW(c.list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, il);
            // the list only frees the image list it holds when it is destroyed; free the old one now
            let old = self.row_images.replace(il);
            if old != 0 {
                ImageList_Destroy(old);
            }
        }
    }

    // ------------------------------------------------------------------ theme
    pub fn apply_theme(&self) {
        unsafe {
            let (p, c) = (self.pal(), self.ctl.get());
            let old = self.brushes.get();
            self.brushes.set(Brushes { bg: CreateSolidBrush(p.bg), field: CreateSolidBrush(p.field) });
            for b in [old.bg, old.field] {
                if !b.is_null() {
                    DeleteObject(b as HGDIOBJ);
                }
            }
            let dark = self.dark.get();
            SendMessageW(c.list, LVM_SETBKCOLOR, 0, p.field as isize);
            SendMessageW(c.list, LVM_SETTEXTCOLOR, 0, p.fg as isize);
            SendMessageW(c.list, LVM_SETTEXTBKCOLOR, 0, p.field as isize);
            SetWindowTheme(c.list, w(if dark { "DarkMode_Explorer" } else { "Explorer" }).as_ptr(), null());
            SetWindowTheme(c.header, w("").as_ptr(), w("").as_ptr()); // the header is drawn by header_draw()
            self.set_titlebar(self.hwnd.get(), dark);
            self.refresh_list_layout();
            RedrawWindow(self.hwnd.get(), null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
        }
    }

    /// The list view only re-measures its header on a size change; nudge it after the header's
    /// font or theme changed, otherwise the first row can end up under the header.
    fn refresh_list_layout(&self) {
        unsafe {
            let c = self.ctl.get();
            if c.list.is_null() {
                return;
            }
            let mut rc: RECT = std::mem::zeroed();
            GetWindowRect(c.list, &mut rc);
            let mut pt = POINT { x: rc.left, y: rc.top };
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(self.hwnd.get(), &mut pt);
            let (wd, ht) = (rc.right - rc.left, rc.bottom - rc.top);
            MoveWindow(c.list, pt.x, pt.y, wd + 1, ht, 1);
            MoveWindow(c.list, pt.x, pt.y, wd, ht, 1);
        }
    }

    pub fn set_titlebar(&self, hwnd: HWND, dark: bool) {
        unsafe {
            let v: i32 = dark as i32;
            for attr in [20u32, 19] {
                if DwmSetWindowAttribute(hwnd, attr as _, &v as *const i32 as *const c_void, 4) == 0 {
                    break;
                }
            }
        }
    }

    fn toggle_theme(&self) {
        self.dark.set(!self.dark.get());
        self.data.borrow_mut().settings.theme = if self.dark.get() { "dark" } else { "light" }.into();
        self.persist();
        self.apply_theme();
        self.update_headings();
        self.set_status(if self.dark.get() { "Dark mode" } else { "Light mode" });
    }

    // ------------------------------------------------------------------ layout
    fn button_width(&self, hdc: HDC, text: &str) -> i32 {
        if text.is_empty() {
            return self.s(36);
        }
        self.s(12 + 16 + 6 + 12) + self.text_width(hdc, text)
    }

    pub fn text_width(&self, hdc: HDC, text: &str) -> i32 {
        unsafe {
            let old = SelectObject(hdc, self.fonts.get().ui as HGDIOBJ);
            let t = w(text);
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(hdc, t.as_ptr(), (t.len() - 1) as i32, &mut sz);
            SelectObject(hdc, old);
            sz.cx
        }
    }

    /// Where everything goes: the sidebar on the left; the header, the boxes, the list and the
    /// status bar in the middle; the details panel on the right (when the window is wide enough).
    fn layout(&self) {
        unsafe {
            let hwnd = self.hwnd.get();
            if hwnd.is_null() || self.ctl.get().list.is_null() {
                return;
            }
            let c = self.ctl.get();
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let (cw, ch) = (rc.right, rc.bottom);
            let (gap, row_h, btn_h) = (self.s(8), self.s(36), self.s(36));
            let side_w = self.s(SIDE_W);
            self.layout_side(RECT { left: 0, top: 0, right: side_w, bottom: ch });
            // the panel only when the list keeps at least 560 px
            let panel_w = self.s(PANEL_W);
            let panel_on = cw - side_w - panel_w - self.s(20) >= self.s(560);
            self.panel_on.set(panel_on);
            let ml = side_w + self.s(24);
            let mr = if panel_on { cw - panel_w - self.s(20) - self.s(16) } else { cw - self.s(20) };
            let hdc = GetDC(hwnd);
            let add_w = self.button_width(hdc, "Add project");
            let check_w = self.button_width(hdc, "Check for updates");
            let mode_w = self.button_width(hdc, "Search: Tags").max(self.button_width(hdc, "Search: All"));
            let kind_w = self.button_width(hdc, "Show: Updates available");
            let clear_w = self.button_width(hdc, "Clear");
            let count_w = self.text_width(hdc, "0000 of 0000 (all tabs)") + self.s(8);
            let stop_w = self.s(7 + 16 + 6 + 7) + self.text_width(hdc, "Stop");
            ReleaseDC(hwnd, hdc);
            let mut batch = BeginDeferWindowPos(40);
            let mut mv = |h: HWND, x: i32, y: i32, w: i32, hh: i32| {
                if !batch.is_null() {
                    batch = DeferWindowPos(batch, h, null_mut(), x, y, w.max(1), hh.max(1), SWP_NOZORDER | SWP_NOACTIVATE);
                }
            };
            let th = self.s(18).min(row_h - 2);
            // header: title on the left; add box, Add and Check for updates on the right
            let top = self.s(20);
            let hy = top + self.s(8);
            let mut x = mr - check_w;
            mv(GetDlgItem(hwnd, ID_CHECK), x, hy, check_w, btn_h);
            x -= gap + add_w;
            mv(GetDlgItem(hwnd, ID_ADD), x, hy, add_w, btn_h);
            let entry_w = ((mr - ml) / 3).clamp(self.s(180), self.s(320));
            let fr = RECT { left: x - gap - entry_w, top: hy, right: x - gap, bottom: hy + row_h };
            self.entry_frame.set(fr);
            mv(c.entry, fr.left + self.s(10), fr.top + (row_h - th) / 2, fr.right - fr.left - 2 * self.s(10), th);
            self.head_rect.set(RECT { left: ml, top, right: fr.left - self.s(16), bottom: top + self.s(52) });
            mv(c.label, 0, 0, 1, 1);
            // search row: [Search: All][ search box ][Show][Clear] n projects
            let y3 = top + self.s(66);
            mv(c.flabel, 0, 0, 1, 1);
            mv(GetDlgItem(hwnd, ID_FMODE), ml, y3, mode_w, row_h);
            let mut x = mr - count_w;
            mv(c.fcount, x, y3, count_w, row_h);
            x -= gap + clear_w;
            mv(GetDlgItem(hwnd, ID_FCLEAR), x, y3, clear_w, row_h);
            x -= gap + kind_w;
            mv(GetDlgItem(hwnd, ID_FKIND), x, y3, kind_w, row_h);
            let fl = ml + mode_w + gap;
            let ff = RECT { left: fl, top: y3, right: (x - gap).max(fl + self.s(40)), bottom: y3 + row_h };
            self.filter_frame.set(ff);
            mv(c.filter, ff.left + self.s(10), ff.top + (row_h - th) / 2, ff.right - ff.left - 2 * self.s(10), th);
            // the list in a rounded card, the status bar under it
            let status_h = self.s(30);
            let card = RECT { left: ml, top: y3 + row_h + self.s(14), right: mr, bottom: ch - status_h - self.s(8) };
            self.list_card.set(card);
            let inset = self.s(6);
            mv(c.list, card.left + 1, card.top + inset, card.right - card.left - 2, card.bottom - card.top - 2 * inset);
            mv(c.last_sync, 0, 0, 1, 1);
            let sb = ch - status_h - self.s(4);
            let mut status_right = mr;
            if self.progress.get() != Prog::Off {
                let stop_h = self.s(24);
                let stop_x = mr - stop_w;
                mv(GetDlgItem(hwnd, ID_STOP), stop_x, sb + (status_h - stop_h) / 2, stop_w, stop_h);
                let bar_w = (((mr - ml) / 4).clamp(self.s(120), self.s(260))).min(stop_x - gap - ml - self.s(160)).max(0);
                let bar_h = self.s(8);
                let bar_x = stop_x - gap - bar_w;
                let bar_y = sb + (status_h - bar_h) / 2;
                self.progress_rect.set(RECT { left: bar_x, top: bar_y, right: bar_x + bar_w, bottom: bar_y + bar_h });
                status_right = bar_x - gap;
            } else {
                self.progress_rect.set(RECT { left: 0, top: 0, right: 0, bottom: 0 });
            }
            mv(c.status, ml, sb, status_right - ml, status_h);
            // the details panel and its controls
            let pr = RECT { left: cw - panel_w - self.s(20), top: self.s(20), right: cw - self.s(20), bottom: ch - self.s(16) };
            self.panel_rect.set(if panel_on { pr } else { RECT { left: 0, top: 0, right: 0, bottom: 0 } });
            let (bt, notes, bottom_top) = self.panel_geometry();
            let pad = self.s(18);
            // Mark as seen, Release page, Repository: the panel's width shared out evenly
            let bgap = self.s(6);
            let bw = (pr.right - pr.left - 2 * pad - 2 * bgap) / 3;
            for (i, id) in [ID_SEEN, ID_OPEN, ID_REPO].into_iter().enumerate() {
                mv(GetDlgItem(hwnd, id), pr.left + pad + i as i32 * (bw + bgap), bt, bw, self.s(32));
            }
            mv(self.notes_edit.get(), notes.left, notes.top, notes.right - notes.left, notes.bottom - notes.top);
            let hdc = GetDC(hwnd);
            let load_w = self.button_width(hdc, "Load release notes");
            let tags_w = self.button_width(hdc, "Edit tags");
            let rem_w = self.button_width(hdc, "Remove");
            ReleaseDC(hwnd, hdc);
            mv(GetDlgItem(hwnd, ID_PNOTES), notes.left, notes.top, load_w, self.s(32));
            mv(GetDlgItem(hwnd, ID_EDITTAGS), pr.left + pad, bottom_top, tags_w, self.s(30));
            mv(GetDlgItem(hwnd, ID_REMOVE), pr.right - pad - rem_w, bottom_top, rem_w, self.s(30));
            if !batch.is_null() {
                EndDeferWindowPos(batch);
            }
            for id in [ID_SEEN, ID_OPEN, ID_REPO, ID_EDITTAGS, ID_REMOVE, ID_PNOTES] {
                if !panel_on {
                    ShowWindow(GetDlgItem(hwnd, id), SW_HIDE);
                }
            }
            if !panel_on {
                ShowWindow(self.notes_edit.get(), SW_HIDE);
            }
            RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE);
            RedrawWindow(c.status, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE);
            self.apply_columns();
            self.refresh_panel();
        }
    }

    fn min_track(&self) -> (i32, i32) {
        unsafe {
            let mut rc = RECT { left: 0, top: 0, right: self.s(SIDE_W + 700), bottom: self.s(520) };
            AdjustWindowRectExForDpi(&mut rc, WS_OVERLAPPEDWINDOW, 0, 0, self.dpi.get());
            (rc.right - rc.left, rc.bottom - rc.top)
        }
    }

    /// Resize every column in proportion to the window (same idea as the Python version).
    fn apply_columns(&self) {
        unsafe {
            let c = self.ctl.get();
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(c.list, &mut rc);
            // with the details panel open, Source and Last checked are in the panel instead
            let hidden = |i: usize| self.panel_on.get() && matches!(COLS[i].0, "source" | "checked");
            let base: Vec<i32> = self.col_base.borrow().iter().enumerate().map(|(i, &v)| if hidden(i) { 0 } else { self.s(v) }).collect();
            let low: Vec<i32> = COL_MIN.iter().enumerate().map(|(i, &v)| if hidden(i) { 0 } else { self.s(v) }).collect();
            let widths = layout_columns(&base, &low, rc.right);
            let changed: Vec<(usize, i32)> = widths
                .iter()
                .enumerate()
                .filter(|(i, wd)| SendMessageW(c.list, LVM_GETCOLUMNWIDTH, *i, 0) as i32 != **wd)
                .map(|(i, wd)| (i, *wd))
                .collect();
            if changed.is_empty() {
                return; // e.g. only the height changed
            }
            SendMessageW(c.list, WM_SETREDRAW, 0, 0);
            for (i, wd) in changed {
                SendMessageW(c.list, LVM_SETCOLUMNWIDTH, i, wd as isize);
            }
            SendMessageW(c.list, WM_SETREDRAW, 1, 0);
            RedrawWindow(c.list, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN); // paint once, later
        }
    }

    /// The user dragged a column border: the new widths become the preferred ones, and the freed
    /// space goes to the last column so no empty strip is left on the right.
    fn after_track(&self) {
        unsafe {
            let c = self.ctl.get();
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(c.list, &mut rc);
            let low: Vec<i32> = COL_MIN.iter().map(|&v| self.s(v)).collect();
            let hidden = |i: usize| self.panel_on.get() && matches!(COLS[i].0, "source" | "checked");
            let mut cur: Vec<i32> = (0..COLS.len()).map(|i| if hidden(i) { 0 } else { (SendMessageW(c.list, LVM_GETCOLUMNWIDTH, i, 0) as i32).max(low[i]) }).collect();
            let slack = rc.right - cur.iter().sum::<i32>();
            if slack > 0 {
                *cur.last_mut().unwrap() += slack;
            }
            let old = self.col_base.borrow().clone();
            *self.col_base.borrow_mut() = cur
                .iter()
                .enumerate()
                .map(|(i, &v)| if self.panel_on.get() && matches!(COLS[i].0, "source" | "checked") { old[i] } else { v * 96 / self.dpi.get() as i32 })
                .collect();
            for (i, wd) in cur.iter().enumerate() {
                SendMessageW(c.list, LVM_SETCOLUMNWIDTH, i, *wd as isize);
            }
            InvalidateRect(c.list, null(), 1);
        }
    }

    // ------------------------------------------------------------------ list
    fn selected_keys(&self) -> Vec<String> {
        let c = self.ctl.get();
        let (data, view) = (self.data.borrow(), self.view.borrow());
        let mut out = Vec::new();
        let mut i = -1isize;
        unsafe {
            loop {
                i = SendMessageW(c.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
                if i < 0 {
                    break;
                }
                if let Some(p) = view.get(i as usize).and_then(|&ix| data.projects.get(ix)) {
                    out.push(project_key(p));
                }
            }
        }
        out
    }

    fn with_selected<R>(&self, f: impl FnOnce(&mut Vec<&mut Project>) -> R) -> R {
        let keys = self.selected_keys();
        let mut data = self.data.borrow_mut();
        let mut sel: Vec<&mut Project> = data.projects.iter_mut().filter(|p| keys.contains(&project_key(p))).collect();
        f(&mut sel)
    }

    /// Call after projects were removed or the whole list was replaced: the old row numbers no
    /// longer match the data, so nothing may be re-selected from them.
    fn forget_view(&self) {
        self.view.borrow_mut().clear();
    }

    /// What is typed in the search box.
    fn filter_query(&self) -> String {
        unsafe {
            let e = self.ctl.get().filter;
            let n = GetWindowTextLengthW(e) as usize;
            let mut buf = vec![0u16; n + 2];
            GetWindowTextW(e, buf.as_mut_ptr(), buf.len() as i32);
            from_wide_buf(&buf)
        }
    }

    fn filter_active(&self) -> bool {
        !self.filter_query().trim().is_empty() || *self.filter_kind.borrow() != "all"
    }

    /// Show > Search all tabs: a search or Show filter looks in every tab, not only the one shown.
    fn toggle_all_tabs(&self) {
        let on = {
            let mut d = self.data.borrow_mut();
            d.settings.search_all_tabs = !d.settings.search_all_tabs;
            d.settings.search_all_tabs
        };
        self.persist();
        self.layout(); // the count next to Clear gets wider or narrower
        self.render();
        self.set_status(if on {
            "Search all tabs: a search or Show filter now looks in every tab (the Repository column names the tab)."
        } else {
            "Search all tabs is off: a search or Show filter looks in the tab shown."
        });
    }

    /// The status line at startup when no check runs (check on launch off): what is in the list.
    fn startup_status(&self) {
        let (n, u, waiting) = {
            let d = self.data.borrow();
            (d.projects.len(), d.projects.iter().filter(|p| has_update(p)).count(), d.settings.resume_keys.len())
        };
        if n == 0 {
            return; // "Add a project to get started." stays
        }
        let mut msg = format!("{} in your list, {} available. Click \"Check for updates\" to refresh them.", plural(n, "project"), plural(u, "update"));
        if waiting > 0 {
            msg.push_str(&format!(" {} wait for the rate limit to reset.", plural(waiting, "project")));
        }
        self.set_status(&msg);
    }

    fn set_kind(&self, kind: &str) {
        *self.filter_kind.borrow_mut() = kind.to_string();
        unsafe { InvalidateRect(GetDlgItem(self.hwnd.get(), ID_FKIND), null(), 1) };
        self.render();
    }

    fn clear_filter(&self) {
        unsafe {
            SetWindowTextW(self.ctl.get().filter, w("").as_ptr());
            KillTimer(self.hwnd.get(), TIMER_FILTER);
            InvalidateRect(GetDlgItem(self.hwnd.get(), ID_FKIND), null(), 1);
        }
        *self.filter_kind.borrow_mut() = "all".to_string();
        self.render();
    }

    fn kind_menu(&self) {
        unsafe {
            let menu = CreatePopupMenu();
            let cur = self.filter_kind.borrow().clone();
            let check = |on: bool| if on { MF_CHECKED } else { 0 };
            for (i, (value, text)) in STATUS_FILTERS.iter().enumerate() {
                AppendMenuW(menu, MF_STRING | check(*value == cur), M_KIND as usize + i + 1, w(text).as_ptr());
                if i == 0 {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
            }
            // Tags: a sub-menu with every tag in use (and "No tags"), so a tag is one click away.
            let tags = all_tags_with_updates(&self.data.borrow().projects);
            let cur_tag = cur.strip_prefix("tag:").map(|t| t.to_lowercase());
            let sub = CreatePopupMenu();
            AppendMenuW(sub, MF_STRING | check(cur == "untagged"), M_UNTAGGED as usize, w("No tags").as_ptr());
            if !tags.is_empty() {
                AppendMenuW(sub, MF_SEPARATOR, 0, null());
            }
            for (i, (tag, n, up)) in tags.iter().enumerate() {
                // "&" would be read as a keyboard shortcut marker; right of the tab: how many
                // projects, and how many of them have an update
                let count = if *up > 0 { format!("{}  \u{00B7}  {} update{}", n, up, if *up == 1 { "" } else { "s" }) } else { n.to_string() };
                let text = format!("{}\t{}", tag.replace('&', "&&"), count);
                let on = cur_tag.as_deref() == Some(tag.to_lowercase().as_str());
                AppendMenuW(sub, MF_STRING | check(on), M_TAGF as usize + i, w(&text).as_ptr());
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            let tagged_view = cur == "untagged" || cur_tag.is_some();
            AppendMenuW(menu, MF_POPUP | check(tagged_view), sub as usize, w("Tag").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            let all_tabs = self.data.borrow().settings.search_all_tabs;
            AppendMenuW(menu, MF_STRING | check(all_tabs), M_ALLTABS as usize, w("Search all tabs").as_ptr());
            let mut rc: RECT = std::mem::zeroed();
            GetWindowRect(GetDlgItem(self.hwnd.get(), ID_FKIND), &mut rc);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, rc.left, rc.bottom, 0, self.hwnd.get(), null()) as u32;
            DestroyMenu(menu); // also destroys the sub-menu
            if cmd == M_UNTAGGED {
                self.set_kind("untagged");
            } else if cmd >= M_TAGF && ((cmd - M_TAGF) as usize) < tags.len() {
                self.set_kind(&format!("tag:{}", tags[(cmd - M_TAGF) as usize].0));
            } else {
                self.run_menu_command(cmd);
            }
        }
    }

    pub fn render(&self) {
        unsafe {
            let c = self.ctl.get();
            let keep = self.selected_keys();
            self.chip_hover.set(None); // row numbers are about to change
            self.suppress.set(true);
            {
                let data = self.data.borrow();
                // "New releases": every project with an update, from every tab
                let all_new = self.all_new.get();
                let kind = if all_new { "update".to_string() } else { self.filter_kind.borrow().clone() };
                let ignored = &data.settings.dup_ignored;
                let tab = data.settings.tab.clone();
                // with "Search all tabs", a search or Show filter looks in every tab
                // a tag or "No tags" (sidebar or Show menu) looks in every tab, like their counts
                let by_tag = kind.starts_with("tag:") || kind == "untagged";
                let wide = all_new || by_tag || (data.settings.search_all_tabs && self.filter_active());
                let shown: Vec<bool> = filter_matches_with(&data.projects, &self.filter_query(), &kind, self.tags_mode.get(), ignored)
                    .into_iter()
                    .zip(&data.projects)
                    .map(|(m, p)| m && listed_in(p, &tab, wide, true))
                    .collect();
                let mut order = sort_order(&data.projects, &self.sort_col.borrow(), self.sort_asc.get());
                if kind == "duplicate" {
                    // each group of possible duplicates together
                    order = duplicate_order(&find_duplicates(&data.projects, ignored), &order);
                }
                let count = shown.iter().filter(|&&b| b).count();
                let total = if wide { data.projects.len() } else { data.projects.iter().filter(|p| in_tab(p, &tab)).count() };
                let mut text = if count != total { format!("{} of {}", count, total) } else { format!("{} project{}", total, if total == 1 { "" } else { "s" }) };
                if wide {
                    text.push_str(" (all tabs)");
                }
                SetWindowTextW(c.fcount, w(&text).as_ptr());
                *self.view.borrow_mut() = order.into_iter().filter(|&i| shown[i]).collect();
            }
            SendMessageW(c.list, LVM_SETITEMCOUNT, self.view.borrow().len(), LVSICF_NOSCROLL as isize);
            let mut st: LVITEMW = std::mem::zeroed();
            st.stateMask = LVIS_SELECTED;
            st.state = 0;
            SendMessageW(c.list, LVM_SETITEMSTATE, usize::MAX, &st as *const LVITEMW as isize);
            st.state = LVIS_SELECTED;
            {
                let (data, view) = (self.data.borrow(), self.view.borrow());
                for (row, &ix) in view.iter().enumerate() {
                    if keep.contains(&project_key(&data.projects[ix])) {
                        SendMessageW(c.list, LVM_SETITEMSTATE, row, &st as *const LVITEMW as isize);
                    }
                }
            }
            InvalidateRect(c.list, null(), 1);
            self.suppress.set(false);
            self.apply_columns();
        }
        self.refresh_tabs(); // update counts on the tabs
        self.refresh_panel();
        // A status message about the filter ("Showing projects tagged ...") is out of date once the
        // filter changed (Esc, Clear, other text, another Show value).
        let stale = self.filter_note.borrow().as_ref().is_some_and(|n| *n != self.filter_state());
        if stale {
            if self.filter_active() {
                self.set_status("");
            } else {
                let total = self.data.borrow().projects.len();
                self.set_status(&format!("Filter cleared: showing all {} project{}.", total, if total == 1 { "" } else { "s" }));
            }
        }
    }

    /// What decides which projects are listed: (search text, Show value, tags-only search).
    fn filter_state(&self) -> (String, String, bool) {
        (self.filter_query().trim().to_string(), self.filter_kind.borrow().clone(), self.tags_mode.get())
    }

    fn cell_text(&self, row: usize, col: usize) -> String {
        let (data, view) = (self.data.borrow(), self.view.borrow());
        let p = match view.get(row).and_then(|&i| data.projects.get(i)) {
            Some(p) => p,
            None => return String::new(),
        };
        match col {
            0 => star_name(p),
            1 if !in_tab(p, &data.settings.tab) => format!("{}  \u{00B7}  in {}", repo_path(p), tab_name_of(p)),
            1 => repo_path(p),
            2 => source_label(p),
            3 => release_label(p),
            4 => published_label(p),
            5 if !self.checking.borrow().is_empty() && self.checking.borrow().contains(&project_key(p)) => "Checking...".to_string(),
            5 => status_text(p),
            6 => checked_label(p),
            _ => tags_label(p),
        }
    }

    fn update_headings(&self) {
        unsafe {
            let c = self.ctl.get();
            let col = self.sort_col.borrow().clone();
            for (i, (id, _)) in COLS.iter().enumerate() {
                let mut item: HDITEMW = std::mem::zeroed();
                item.mask = HDI_FORMAT;
                SendMessageW(c.header, HDM_GETITEMW, i, &mut item as *mut HDITEMW as isize);
                item.fmt &= !(HDF_SORTUP | HDF_SORTDOWN);
                item.fmt |= HDF_LEFT;
                if *id == col {
                    item.fmt |= if self.sort_asc.get() { HDF_SORTUP } else { HDF_SORTDOWN };
                }
                SendMessageW(c.header, HDM_SETITEMW, i, &item as *const HDITEMW as isize);
            }
        }
    }

    fn sort_by(&self, col: usize) {
        let id = COLS[col].0;
        if !SORTABLE.contains(&id) {
            return;
        }
        if *self.sort_col.borrow() == id {
            self.sort_asc.set(!self.sort_asc.get());
        } else {
            *self.sort_col.borrow_mut() = id.to_string();
            self.sort_asc.set(id != "published"); // A-Z for names and tags, newest first for dates
        }
        {
            let mut d = self.data.borrow_mut();
            d.settings.sort_col = id.to_string();
            d.settings.sort_asc = self.sort_asc.get();
        }
        self.persist();
        self.update_headings();
        self.render();
    }

    // ------------------------------------------------------------------ status / persistence
    pub fn set_status(&self, text: &str) {
        *self.filter_note.borrow_mut() = None; // a new message never describes the filter (see filter_by_tag)
        *self.status_text.borrow_mut() = text.to_string();
        unsafe {
            SetWindowTextW(self.ctl.get().status, w(text).as_ptr());
        }
    }

    /// Shows the stored last-sync time in the bottom bar.
    fn update_last_sync(&self) {
        let text = last_sync_label(&self.data.borrow().settings.last_sync);
        unsafe {
            SetWindowTextW(self.ctl.get().last_sync, w(&text).as_ptr());
        }
        self.refresh_side();
    }

    /// Records "now" as the last sync (saved with the next persist).
    fn mark_synced(&self) {
        self.data.borrow_mut().settings.last_sync = now_iso();
        self.update_last_sync();
    }

    /// Launch refresh: sync stars (when an account is set up), then check every project for updates.
    fn startup_refresh(&self) {
        let has_account = {
            let s = &self.data.borrow().settings;
            !s.github_user.is_empty() || !s.token.trim().is_empty()
        };
        if has_account {
            self.startup_chain.set(true);
            self.sync_stars();
            if !self.busy.get() {
                self.startup_chain.set(false);
                self.startup_check();
            }
        } else {
            self.startup_check();
        }
    }

    fn startup_check(&self) {
        if !self.data.borrow().projects.is_empty() {
            self.check_updates();
        }
    }

    pub fn persist(&self) {
        if self.read_only.get() {
            return; // the file needs a newer version (see after_load)
        }
        if !self.seal_token() {
            message_box(self.hwnd.get(), "Windows could not encrypt the GitHub token, so it was not saved. Everything else was.", MB_OK | MB_ICONWARNING);
        }
        let text = data_to_json(&self.data.borrow());
        if let Err(e) = write_atomic(&self.data_path, &text) {
            message_box(self.hwnd.get(), &format!("Could not save projects.json:\n{}", e), MB_OK | MB_ICONERROR);
        }
    }

    pub fn token(&self) -> String {
        self.data.borrow().settings.token.trim().to_string()
    }

    fn on_select(&self) {
        if self.suppress.get() {
            return;
        }
        let keys = self.selected_keys();
        if keys.len() == 1 {
            let text = {
                let d = self.data.borrow();
                d.projects.iter().find(|p| project_key(p) == keys[0]).map(|p| match &p.error {
                    Some(e) => e.clone(),
                    None if p.description.is_empty() => NO_DESCRIPTION.to_string(),
                    None => p.description.clone(),
                })
            };
            if let Some(t) = text {
                self.set_status(&t);
            }
        }
        self.refresh_panel();
    }

    fn set_busy(&self, busy: bool, text: Option<&str>) {
        self.busy.set(busy);
        unsafe {
            for id in [ID_ADD, ID_CHECK] {
                EnableWindow(GetDlgItem(self.hwnd.get(), id), (!busy) as i32);
            }
        }
        if let Some(t) = text {
            self.set_status(t);
        }
        self.refresh_side(); // Sync stars greys out while busy
    }

    // ------------------------------------------------------------------ progress
    /// Show `pr` in the bottom bar and on the taskbar button. The Stop button is shown with it.
    fn set_progress(&self, pr: Prog) {
        let was = self.progress.get();
        if was == pr {
            return;
        }
        self.progress.set(pr);
        let hwnd = self.hwnd.get();
        unsafe {
            if (was == Prog::Off) != (pr == Prog::Off) {
                let stop = GetDlgItem(hwnd, ID_STOP);
                if pr == Prog::Off && GetFocus() == stop {
                    SetFocus(self.ctl.get().list);
                }
                EnableWindow(stop, 1);
                self.stop_hot.set(false);
                ShowWindow(stop, if pr == Prog::Off { SW_HIDE } else { SW_SHOWNA });
                self.layout();
            }
            if pr == Prog::Busy {
                SetTimer(hwnd, TIMER_PROGRESS, 30, None);
            } else {
                KillTimer(hwnd, TIMER_PROGRESS);
            }
        }
        self.redraw_progress();
        self.update_taskbar();
    }

    fn update_taskbar(&self) {
        if !self.taskbar_tried.get() {
            self.taskbar_tried.set(true);
            *self.taskbar.borrow_mut() = Taskbar::new();
        }
        if let Some(tb) = self.taskbar.borrow().as_ref() {
            let hwnd = self.hwnd.get();
            match self.progress.get() {
                Prog::Off => tb.set(hwnd, TBPF_NOPROGRESS, 0, 0),
                Prog::Busy => tb.set(hwnd, TBPF_INDETERMINATE, 0, 0),
                Prog::Part(done, total) => tb.set(hwnd, TBPF_NORMAL, done as u64, total as u64),
            }
        }
    }

    fn redraw_progress(&self) {
        let r = self.progress_rect.get();
        if r.right > r.left {
            unsafe {
                RedrawWindow(self.hwnd.get(), &r, null_mut(), RDW_INVALIDATE | RDW_ERASE);
            }
        }
    }

    /// The Stop button: the running check or star sync stops before its next request. Projects
    /// already checked keep their new state.
    fn stop_running(&self) {
        if let Some(flag) = self.cancel.borrow().as_ref() {
            flag.store(true, Ordering::SeqCst);
        }
        self.startup_chain.set(false); // no full check after a stopped star sync
        unsafe {
            EnableWindow(GetDlgItem(self.hwnd.get(), ID_STOP), 0);
        }
        self.set_status("Stopping ...");
    }

    /// A fresh Stop flag for a check or star sync that is starting.
    fn new_cancel(&self) -> Arc<std::sync::atomic::AtomicBool> {
        let flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        *self.cancel.borrow_mut() = Some(flag.clone());
        flag
    }

    // ------------------------------------------------------------------ actions
    fn add_project(&self) {
        if self.busy.get() {
            return;
        }
        let hwnd = self.hwnd.get();
        let text = unsafe {
            let e = self.ctl.get().entry;
            let n = GetWindowTextLengthW(e) as usize;
            let mut buf = vec![0u16; n + 2];
            GetWindowTextW(e, buf.as_mut_ptr(), buf.len() as i32);
            from_wide_buf(&buf)
        };
        let pref = match parse_project_ref(&text) {
            Some(x) => x,
            None => {
                message_box(
                    hwnd,
                    "Enter a project URL such as\nhttps://github.com/owner/repo,\nhttps://codeberg.org/owner/repo or https://gitlab.com/group/project\n(any GitLab, Gitea or Forgejo server works), or just owner/repo for GitHub.",
                    MB_OK | MB_ICONERROR,
                );
                return;
            }
        };
        let (owner, repo) = split_path(&pref.segs);
        let shown = if pref.host.is_empty() { format!("{}/{}", owner, repo) } else { format!("{}/{}/{}", host_label(&pref.host), owner, repo) };
        if self.data.borrow().projects.iter().any(|p| project_key(p) == shown.to_lowercase()) {
            message_box(hwnd, &format!("{} is already in the list.", shown), MB_OK | MB_ICONINFORMATION);
            return;
        }
        if self.data.borrow().projects.len() >= MAX_PROJECTS {
            message_box(hwnd, &format!("The list is full ({} projects).", MAX_PROJECTS), MB_OK | MB_ICONINFORMATION);
            return;
        }
        let token = self.token();
        self.set_busy(true, Some(&format!("Adding {} ...", shown)));
        let net = self.net.clone();
        let target = hwnd as usize;
        std::thread::spawn(move || {
            if !pref.host.is_empty() {
                // another host: public repositories only, official releases only
                let result = resolve_project(&*net, &pref.host, pref.kind.as_deref(), &pref.segs, true).map_err(|e| e.to_string());
                post_job(target, Job::Added(result.map(|(info, latest)| (info, Some(latest)))));
                return;
            }
            let result = (|| {
                let latest = get_latest(&*net, &owner, &repo, &token, true).map_err(|e| e.to_string());
                let info = match fetch_repo_info(&*net, &owner, &repo, &token) {
                    Ok(i) => i,
                    Err(GitHubError::NotFound(m)) => return Err(m),
                    // API unavailable (e.g. rate-limited): the release feed is enough.
                    Err(_) => RepoInfo { owner: owner.clone(), repo: repo.clone(), title: repo.clone(), description: String::new(), html_url: format!("https://github.com/{}/{}", owner, repo), host: None, kind: None, topics: Vec::new() },
                };
                Ok((info, latest?))
            })();
            post_job(target, Job::Added(result));
        });
    }

    fn mark_seen(&self) {
        if self.selected_keys().is_empty() {
            self.set_status("Select one or more projects first.");
            return;
        }
        let n = self.with_selected(|sel| {
            let mut n = 0;
            for p in sel.iter_mut() {
                if has_update(p) {
                    if let Some(l) = p.latest.clone() {
                        p.seen_id = Some(l.id);
                        p.seen_tag = Some(l.tag);
                        n += 1;
                    }
                }
            }
            n
        });
        self.persist();
        self.render();
        self.set_status(&if n > 0 { format!("Marked {} project(s) as seen.", n) } else { "No updates to mark in the selection.".to_string() });
    }

    fn first_selected(&self) -> Option<Project> {
        let keys = self.selected_keys();
        let first = keys.first()?.clone();
        self.data.borrow().projects.iter().find(|p| project_key(p) == first).cloned()
    }

    fn open_release(&self) {
        match self.first_selected() {
            None => self.set_status("Select a project first."),
            Some(p) => {
                shell_open(&safe_url(p.latest.as_ref().map(|l| l.url.as_str()), &project_base(&p), &release_page(&p)));
            }
        }
    }

    fn open_repo(&self) {
        if let Some(p) = self.first_selected() {
            shell_open(&safe_url(Some(&p.html_url), &project_base(&p), &repo_page(&p)));
        }
    }

    fn toggle_favorite(&self) {
        if self.selected_keys().is_empty() {
            self.set_status("Select one or more projects first.");
            return;
        }
        let (add, n) = self.with_selected(|sel| {
            let add = !sel.iter().all(|p| p.favorite);
            for p in sel.iter_mut() {
                p.favorite = add;
            }
            (add, sel.len())
        });
        self.persist();
        self.render();
        self.set_status(&format!("{} {} project(s) {} favorites.", if add { "Added" } else { "Removed" }, n, if add { "to" } else { "from" }));
    }

    fn toggle_prerelease(&self) {
        let include = self.with_selected(|sel| {
            let new = !sel.first().map_or(true, |p| p.include_prereleases);
            for p in sel.iter_mut() {
                p.include_prereleases = new;
            }
            new
        });
        self.persist();
        self.set_status(if include {
            "Pre-releases included (uses the free release feed). Click \"Check for updates\" to apply."
        } else {
            "Stable-only mode uses the GitHub API, which is rate-limited without a token. Click \"Check for updates\" to apply."
        });
    }

    fn remove_selected(&self) {
        let keys = self.selected_keys();
        if keys.is_empty() {
            self.set_status("Select a project first.");
            return;
        }
        let names = {
            let d = self.data.borrow();
            let list: Vec<String> = d.projects.iter().filter(|p| keys.contains(&project_key(p))).map(display_name).collect();
            list.iter().take(3).cloned().collect::<Vec<_>>().join(", ") + if list.len() > 3 { "..." } else { "" }
        };
        // two-way star sync: the GitHub ones are unstarred too
        let unstar = if self.data.borrow().settings.stars_two_way { github_targets(&self.data.borrow().projects, &keys) } else { Vec::new() };
        if !unstar.is_empty() && self.busy.get() {
            message_box(self.hwnd.get(), "Wait for the current check or sync to finish, then remove again (removing also unstars on GitHub).", MB_OK | MB_ICONINFORMATION);
            return;
        }
        let also = if unstar.is_empty() {
            String::new()
        } else if unstar.len() == keys.len() && keys.len() == 1 {
            "\n\nIt will also be unstarred on your GitHub account.".to_string()
        } else {
            format!("\n\n{} of them will also be unstarred on your GitHub account.", unstar.len())
        };
        if message_box(self.hwnd.get(), &format!("Remove {} project(s)?\n{}{}", keys.len(), names, also), MB_YESNO | MB_ICONQUESTION) != IDYES {
            return;
        }
        self.data.borrow_mut().projects.retain(|p| !keys.contains(&project_key(p)));
        self.forget_view();
        self.persist();
        self.render();
        self.set_status(&format!("Removed {} project(s).", keys.len()));
        self.run_star_job(unstar, false);
    }

    /// Key of the row with the keyboard focus (the one right-clicked), if any.
    fn focused_key(&self) -> Option<String> {
        let row = unsafe { SendMessageW(self.ctl.get().list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize) };
        let (data, view) = (self.data.borrow(), self.view.borrow());
        usize::try_from(row).ok().and_then(|r| view.get(r)).and_then(|&i| data.projects.get(i)).map(project_key)
    }

    /// Merge the selected projects into one (right-click > Merge duplicates...).
    fn merge_selected(&self) {
        let keys = self.selected_keys();
        if keys.len() < 2 {
            self.set_status("Select two or more projects to merge.");
            return;
        }
        let (auto, names) = {
            let d = self.data.borrow();
            let members: Vec<usize> = (0..d.projects.len()).filter(|&i| keys.contains(&project_key(&d.projects[i]))).collect();
            let keep = pick_keeper(&d.projects, &members);
            let names: Vec<(String, String)> = members.iter().map(|&i| (project_key(&d.projects[i]), format!("{}/{}", d.projects[i].owner, d.projects[i].repo))).collect();
            (project_key(&d.projects[keep]), names)
        };
        let label = |k: &str| names.iter().find(|n| n.0 == k).map(|n| n.1.clone()).unwrap_or_default();
        let others = |k: &str| names.iter().filter(|n| n.0 != k).map(|n| n.1.clone()).collect::<Vec<_>>().join("\n   ");
        let focused = self.focused_key().filter(|k| *k != auto && keys.contains(k));
        let body = format!(
            "Merge {} projects into one?\n\nKeep:\n   {}\nRemove:\n   {}\n\nThe kept project gets all of their tags, is a favorite if any of them was, and keeps a custom name.",
            keys.len(), label(&auto), others(&auto)
        );
        let keep = match &focused {
            Some(f) => {
                let text = format!("{}\n\nYes = merge like this\nNo = keep the row you right-clicked instead ({})\nCancel = do nothing", body, label(f));
                match message_box(self.hwnd.get(), &text, MB_YESNOCANCEL | MB_ICONQUESTION) {
                    IDYES => auto.clone(),
                    IDNO => f.clone(),
                    _ => return,
                }
            }
            None => {
                if message_box(self.hwnd.get(), &body, MB_OKCANCEL | MB_ICONQUESTION) != IDOK {
                    return;
                }
                auto.clone()
            }
        };
        let result = merge_duplicates_keeping(&mut self.data.borrow_mut().projects, &keys, Some(&keep));
        self.forget_view();
        self.persist();
        self.render();
        match result {
            Some((kept, removed)) => self.set_status(&format!("Merged into {}: removed {}.", kept, removed.join(", "))),
            None => self.set_status("Nothing merged."),
        }
    }

    /// Mark the selected projects as not duplicates of each other (right-click > Not duplicates).
    fn not_duplicates(&self) {
        let keys = self.selected_keys();
        if keys.len() < 2 {
            self.set_status("Select two or more projects first.");
            return;
        }
        ignore_duplicates(&mut self.data.borrow_mut().settings.dup_ignored, &keys);
        self.persist();
        self.render();
        self.set_status(&format!("{} projects marked as not duplicates of each other; they are no longer listed together under Possible duplicates.", keys.len()));
    }

    fn rename_selected(&self) {
        unsafe {
            let c = self.ctl.get();
            let i = SendMessageW(c.list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
            if self.selected_keys().len() != 1 || i < 0 {
                self.set_status("Select one project to rename.");
                return;
            }
            self.hide_pencil();
            SetFocus(c.list);
            SendMessageW(c.list, LVM_EDITLABELW, i as usize, 0);
        }
    }

    fn reset_names(&self) {
        let n = self.with_selected(|sel| {
            let mut n = 0;
            for p in sel.iter_mut() {
                if p.custom_name.take().is_some() {
                    n += 1;
                }
            }
            n
        });
        if n == 0 {
            self.set_status("Nothing to reset: the selection has no custom name.");
            return;
        }
        self.persist();
        self.render();
        self.set_status(&format!("Reset {} name(s) to the GitHub name.", n));
    }

    fn popup_menu(&self, x: i32, y: i32) {
        unsafe {
            let sel = self.with_selected(|s| s.iter().map(|p| (p.include_prereleases, p.custom_name.is_some(), p.favorite)).collect::<Vec<_>>());
            if sel.is_empty() {
                return;
            }
            let menu = CreatePopupMenu();
            let add = |id: u32, text: &str, flags: u32| {
                AppendMenuW(menu, MF_STRING | flags, id as usize, w(text).as_ptr());
            };
            add(M_OPEN, "Open release page", 0);
            add(M_NOTES, "Release notes...", if sel.len() == 1 && self.first_selected().is_some_and(|p| p.latest.is_some()) { 0 } else { MF_GRAYED });
            add(M_REPO, "Open repository", 0);
            add(M_CHECKSEL, "Check selected", 0);
            add(M_SEEN, "Mark as seen", 0);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(M_FAV, if sel.iter().all(|s| s.2) { "Remove from favorites" } else { "Add to favorites" }, 0);
            add(M_TAGS, "Edit tags...\tCtrl+T", 0);
            let sub = self.move_submenu(&self.selected_keys());
            AppendMenuW(menu, MF_POPUP, sub as usize, w("Move to tab").as_ptr());
            // Remove tag > the tags of the selected projects (taken off those projects only; renaming
            // or deleting a tag in every project is in Tag settings)
            let all = all_tags(&self.data.borrow().projects);
            let keys = self.selected_keys();
            let mine: Vec<(String, usize)> = {
                let d = self.data.borrow();
                let sel: Vec<Project> = d.projects.iter().filter(|p| keys.contains(&project_key(p))).cloned().collect();
                all_tags(&sel)
            };
            let dsub = CreatePopupMenu();
            for (i, (t, n)) in mine.iter().enumerate() {
                let label = if keys.len() > 1 { format!("{}\t{}", t.replace('&', "&&"), n) } else { t.replace('&', "&&") };
                AppendMenuW(dsub, MF_STRING, M_DELTAG as usize + i, w(&label).as_ptr());
            }
            AppendMenuW(menu, MF_POPUP | if mine.is_empty() { MF_GRAYED } else { 0 }, dsub as usize, w("Remove tag").as_ptr());
            // Tag color > every tag in use > the colours
            let mut swatches = Vec::new();
            let csub = CreatePopupMenu();
            for (i, (t, _)) in all.iter().enumerate() {
                let (cm, bmps) = self.color_menu(t, M_TAGCOLOR + i as u32 * 16);
                swatches.extend(bmps);
                AppendMenuW(csub, MF_POPUP, cm as usize, w(&t.replace('&', "&&")).as_ptr());
            }
            AppendMenuW(menu, MF_POPUP | if all.is_empty() { MF_GRAYED } else { 0 }, csub as usize, w("Tag color").as_ptr());
            add(M_TAGSET, "Tag settings...", 0);
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(M_RENAME, "Rename...\tF2", if sel.len() == 1 { 0 } else { MF_GRAYED });
            add(M_RESET, "Reset name", if sel.iter().any(|s| s.1) { 0 } else { MF_GRAYED });
            add(M_PRE, "Include pre-releases", if sel[0].0 { MF_CHECKED } else { 0 });
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(M_MERGE, "Merge duplicates...", if sel.len() >= 2 { 0 } else { MF_GRAYED });
            add(M_NOTDUP, "Not duplicates", if sel.len() >= 2 { 0 } else { MF_GRAYED });
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            add(M_REMOVE, "Remove", 0);
            let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, self.hwnd.get(), null()) as u32;
            DestroyMenu(menu); // also destroys the Rename tag sub-menu
            for b in swatches {
                DeleteObject(b as HGDIOBJ);
            }
            if cmd >= M_TAGCOLOR && (((cmd - M_TAGCOLOR) / 16) as usize) < all.len() {
                let tag = all[((cmd - M_TAGCOLOR) / 16) as usize].0.clone();
                self.color_command(&tag, (cmd - M_TAGCOLOR) % 16);
            } else if cmd >= M_DELTAG && ((cmd - M_DELTAG) as usize) < mine.len() {
                self.remove_tag(&keys, &mine[(cmd - M_DELTAG) as usize].0);
            } else {
                self.run_menu_command(cmd);
            }
        }
    }

    fn run_menu_command(&self, cmd: u32) {
        if cmd == M_MOVE_NEW || (M_MOVE_NONE..M_MOVE_BASE + MAX_TABS as u32).contains(&cmd) {
            self.move_selected_to(cmd);
            return;
        }
        match cmd {
            M_OPEN => self.open_release(),
            M_NOTES => self.show_release_notes(),
            M_ALLTABS => self.toggle_all_tabs(),
            M_REPO => self.open_repo(),
            M_SEEN => self.mark_seen(),
            M_CHECKSEL => self.check_projects(Some(self.selected_keys())),
            M_FAV => self.toggle_favorite(),
            M_TAGS => self.edit_tags(),
            M_RENAME => self.rename_selected(),
            M_RESET => self.reset_names(),
            M_PRE => self.toggle_prerelease(),
            M_REMOVE => self.remove_selected(),
            M_MERGE => self.merge_selected(),
            M_NOTDUP => self.not_duplicates(),
            M_TAGSET => dialogs::show_tag_settings(self, self.hwnd.get(), None),
            n if n > M_KIND && (n - M_KIND) as usize <= STATUS_FILTERS.len() => self.set_kind(STATUS_FILTERS[(n - M_KIND - 1) as usize].0),
            M_COPY => {
                copy_to_clipboard(self.hwnd.get(), &self.status_text.borrow());
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ drawing
    // ---- hover pencil ----
    fn hide_pencil(&self) {
        unsafe {
            let pc = self.pencil.get();
            if !pc.is_null() && IsWindowVisible(pc) != 0 {
                ShowWindow(pc, SW_HIDE);
            }
            self.pencil_row.set(-1);
            KillTimer(self.hwnd.get(), TIMER_PENCIL);
        }
    }

    /// Mouse moved over the list (called from the list's subclass).
    unsafe fn list_mouse_move(&self, x: i32, y: i32) {
        let c = self.ctl.get();
        if GetFocus() != c.list && !GetFocus().is_null() && GetParent(GetFocus()) == c.list {
            return; // a rename box is open
        }
        let mut hti: LVHITTESTINFO = std::mem::zeroed();
        hti.pt = POINT { x, y };
        let row = SendMessageW(c.list, LVM_HITTEST, 0, &mut hti as *mut LVHITTESTINFO as isize);
        if row < 0 || row as usize >= self.view.borrow().len() {
            return; // the timer hides the pencil once the mouse is really gone
        }
        if row == self.pencil_row.get() && IsWindowVisible(self.pencil.get()) != 0 {
            return;
        }
        let mut r: RECT = std::mem::zeroed();
        r.left = LVIR_BOUNDS as i32;
        r.top = 0;
        SendMessageW(c.list, LVM_GETSUBITEMRECT, row as usize, &mut r as *mut RECT as isize);
        let col_right = SendMessageW(c.list, LVM_GETCOLUMNWIDTH, 0, 0) as i32 - GetScrollPos(c.list, SB_HORZ);
        let size = self.s(20);
        let mut hr: RECT = std::mem::zeroed();
        GetWindowRect(c.header, &mut hr);
        if r.top < hr.bottom - hr.top {
            return; // under the header
        }
        let mut pt = POINT { x: (col_right - size - self.s(4)).max(0), y: r.top + ((r.bottom - r.top) - size) / 2 };
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(c.list, &mut cr);
        if pt.y + size > cr.bottom || pt.x + size > cr.right {
            // the row is cut off at the bottom (or the column is scrolled away): the pencil would
            // stick out of the list, over the status bar
            self.hide_pencil();
            return;
        }
        MapWindowPoints(c.list, self.hwnd.get(), &mut pt, 1);
        self.pencil_row.set(row);
        SetWindowPos(self.pencil.get(), HWND_TOP, pt.x, pt.y, size, size, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        RedrawWindow(self.pencil.get(), null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
        SetTimer(self.hwnd.get(), TIMER_PENCIL, 120, None);
    }

    fn pencil_tick(&self) {
        unsafe {
            let mut pt: POINT = std::mem::zeroed();
            GetCursorPos(&mut pt);
            let (c, pc) = (self.ctl.get(), self.pencil.get());
            let mut lr: RECT = std::mem::zeroed();
            let mut pr: RECT = std::mem::zeroed();
            GetWindowRect(c.list, &mut lr);
            GetWindowRect(pc, &mut pr);
            let inside = |r: &RECT| pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom;
            if !(inside(&lr) || inside(&pr)) || WindowFromPoint(pt).is_null() {
                self.hide_pencil();
            }
        }
    }

    fn pencil_clicked(&self) {
        let row = self.pencil_row.get();
        self.hide_pencil();
        self.rename_row(row);
    }

    /// Select just this row and open the inline name editor on it.
    fn rename_row(&self, row: isize) {
        if row >= 0 {
            unsafe {
                let c = self.ctl.get();
                let mut one: LVITEMW = std::mem::zeroed();
                one.stateMask = LVIS_SELECTED;
                SendMessageW(c.list, LVM_SETITEMSTATE, usize::MAX, &one as *const LVITEMW as isize);
                one.state = LVIS_SELECTED | LVIS_FOCUSED;
                one.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                SendMessageW(c.list, LVM_SETITEMSTATE, row as usize, &one as *const LVITEMW as isize);
                SetFocus(c.list);
                SendMessageW(c.list, LVM_EDITLABELW, row as usize, 0);
            }
        }
    }

    // ------------------------------------------------------------------ messages
    unsafe fn on_notify(&self, nm: *const NMHDR) -> isize {
        let c = self.ctl.get();
        let h = &*nm;
        if h.hwndFrom == c.tip && h.code == TTN_GETDISPINFOW {
            let di = &mut *(nm as *mut NMTTDISPINFOW);
            let text = if self.dark.get() { "Switch to light mode" } else { "Switch to dark mode" };
            *self.tip_text.borrow_mut() = w(text);
            di.lpszText = self.tip_text.borrow().as_ptr() as *mut u16;
            return 0;
        }
        if h.hwndFrom == c.header {
            // a column hidden while the details panel is open cannot be dragged open
            if h.code == HDN_BEGINTRACKW {
                let i = (*(nm as *const NMHEADERW)).iItem as usize;
                if self.panel_on.get() && COLS.get(i).is_some_and(|col| matches!(col.0, "source" | "checked")) {
                    return 1;
                }
            }
            if h.code == HDN_ENDTRACKW || h.code == HDN_DIVIDERDBLCLICKW {
                PostMessageW(self.hwnd.get(), WM_TRACKED, 0, 0);
            }
            return 0;
        }
        if h.hwndFrom != c.list {
            return 0;
        }
        match h.code {
            NM_CUSTOMDRAW => self.custom_draw(nm as *mut NMLVCUSTOMDRAW),
            LVN_GETDISPINFOW => {
                let di = &mut *(nm as *mut NMLVDISPINFOW);
                if di.item.mask & LVIF_TEXT != 0 && !di.item.pszText.is_null() && di.item.cchTextMax > 0 {
                    let text: Vec<u16> = self.cell_text(di.item.iItem as usize, di.item.iSubItem as usize).encode_utf16().collect();
                    let n = text.len().min(di.item.cchTextMax as usize - 1);
                    std::ptr::copy_nonoverlapping(text.as_ptr(), di.item.pszText, n);
                    *di.item.pszText.add(n) = 0;
                }
                0
            }
            LVN_ITEMCHANGED => {
                let n = &*(nm as *const NMLISTVIEW);
                if n.uChanged & LVIF_STATE != 0 && (n.uNewState ^ n.uOldState) & LVIS_SELECTED != 0 {
                    self.on_select();
                }
                0
            }
            LVN_COLUMNCLICK => {
                let n = &*(nm as *const NMLISTVIEW);
                self.sort_by(n.iSubItem as usize);
                0
            }
            NM_DBLCLK => {
                let n = &*(nm as *const NMITEMACTIVATE);
                if n.iItem >= 0 {
                    // which column was double-clicked?
                    let mut hti: LVHITTESTINFO = std::mem::zeroed();
                    hti.pt = n.ptAction;
                    let row = SendMessageW(c.list, LVM_SUBITEMHITTEST, 0, &mut hti as *mut LVHITTESTINFO as isize);
                    if row >= 0 && hti.iSubItem == 0 {
                        self.hide_pencil();
                        self.rename_row(row); // Project column: rename, same as the pencil
                    } else if row >= 0 && COLS.get(hti.iSubItem as usize).map(|c| c.0) == Some("tags") {
                        self.edit_tags(); // Tags column: edit the tags
                    } else {
                        self.open_release();
                    }
                }
                0
            }
            NM_RCLICK => {
                let n = &*(nm as *const NMITEMACTIVATE);
                // on a tag pill: that tag's own menu instead of the row menu
                if let Some((row, Ok(i))) = self.chip_hit(n.ptAction.x, n.ptAction.y) {
                    if let Some(tag) = self.row_tags(row).get(i).cloned() {
                        self.pill_menu(&tag, row);
                        return 0;
                    }
                }
                if n.iItem >= 0 {
                    let st = SendMessageW(c.list, LVM_GETITEMSTATE, n.iItem as usize, LVIS_SELECTED as isize) as u32;
                    if st & LVIS_SELECTED == 0 {
                        let mut off: LVITEMW = std::mem::zeroed();
                        off.stateMask = LVIS_SELECTED;
                        SendMessageW(c.list, LVM_SETITEMSTATE, usize::MAX, &off as *const LVITEMW as isize);
                        off.state = LVIS_SELECTED | LVIS_FOCUSED;
                        off.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
                        SendMessageW(c.list, LVM_SETITEMSTATE, n.iItem as usize, &off as *const LVITEMW as isize);
                    }
                    let mut pt: POINT = std::mem::zeroed();
                    GetCursorPos(&mut pt);
                    self.popup_menu(pt.x, pt.y);
                }
                0
            }
            LVN_KEYDOWN => {
                let k = &*(nm as *const NMLVKEYDOWN);
                if k.wVKey == VK_DELETE {
                    self.remove_selected();
                } else if k.wVKey == VK_F2 {
                    self.rename_selected();
                } else if k.wVKey == b'T' as u16 && GetKeyState(VK_CONTROL as i32) < 0 {
                    self.edit_tags();
                } else if k.wVKey == b'A' as u16 && GetKeyState(VK_CONTROL as i32) < 0 {
                    // Ctrl+A: select every listed project (a filter limits it); -1 = all items
                    let mut st: LVITEMW = std::mem::zeroed();
                    st.stateMask = LVIS_SELECTED;
                    st.state = LVIS_SELECTED;
                    SendMessageW(c.list, LVM_SETITEMSTATE, usize::MAX, &st as *const LVITEMW as isize);
                } else if k.wVKey == 0x41 /* A */ && GetKeyState(VK_CONTROL as i32) < 0 {
                    // Ctrl+A: select every listed row (the list view does not do this by itself)
                    let mut st: LVITEMW = std::mem::zeroed();
                    st.stateMask = LVIS_SELECTED;
                    st.state = LVIS_SELECTED;
                    SendMessageW(c.list, LVM_SETITEMSTATE, usize::MAX, &st as *const LVITEMW as isize);
                }
                0
            }
            LVN_BEGINLABELEDIT => {
                let di = &*(nm as *const NMLVDISPINFOW);
                let edit = SendMessageW(c.list, LVM_GETEDITCONTROL, 0, 0) as HWND;
                if !edit.is_null() {
                    // The cell shows a star for favorites; the box must hold the plain name.
                    let raw = {
                        let (data, view) = (self.data.borrow(), self.view.borrow());
                        view.get(di.item.iItem as usize).and_then(|&i| data.projects.get(i)).map(display_name)
                    };
                    if let Some(raw) = raw {
                        SetWindowTextW(edit, w(&raw).as_ptr());
                    }
                    SendMessageW(edit, EM_SETLIMIT, MAX_CUSTOM_NAME * 2, 0);
                    SendMessageW(edit, EM_SETSEL, 0, -1);
                }
                0
            }
            LVN_ENDLABELEDIT => {
                let di = &*(nm as *const NMLVDISPINFOW);
                if !di.item.pszText.is_null() {
                    let text = from_wide_ptr(di.item.pszText);
                    let key = self.view.borrow().get(di.item.iItem as usize).map(|&i| project_key(&self.data.borrow().projects[i]));
                    if let Some(k) = key {
                        *self.pending_rename.borrow_mut() = Some((k, text));
                        PostMessageW(self.hwnd.get(), WM_RENAMED, 0, 0); // applied after the edit box is gone
                    }
                }
                0
            }
            _ => 0,
        }
    }

    unsafe fn on_command(&self, id: i32, notify: u32, from: HWND) {
        let _ = from;
        match id {
            ID_ADD => self.add_project(),
            ID_CHECK if self.all_new.get() => self.check_projects(None),
            ID_CHECK => self.check_updates(),
            ID_REPO => self.open_repo(),
            ID_EDITTAGS => self.edit_tags(),
            ID_PNOTES => {
                if let Some(p) = self.panel_project() {
                    self.load_panel_notes(&p);
                    self.refresh_panel();
                }
            }
            ID_SEEN => self.mark_seen(),
            ID_OPEN => self.open_release(),
            ID_REMOVE => self.remove_selected(),
            ID_SETTINGS => dialogs::show_settings(self),
            ID_THEME => self.toggle_theme(),
            ID_STOP => self.stop_running(),
            ID_PENCIL => self.pencil_clicked(),
            ID_ENTRY => {
                if notify == EN_SETFOCUS as u32 || notify == EN_KILLFOCUS as u32 {
                    let fr = self.entry_frame.get();
                    InvalidateRect(self.hwnd.get(), &fr, 1);
                }
            }
            ID_FILTER => {
                if notify == EN_CHANGE as u32 {
                    SetTimer(self.hwnd.get(), TIMER_FILTER, 150, None); // re-list shortly after the last keystroke
                    if !self.setting_filter.get() {
                        self.update_suggestions();
                    }
                } else if notify == EN_SETFOCUS as u32 || notify == EN_KILLFOCUS as u32 {
                    let fr = self.filter_frame.get();
                    InvalidateRect(self.hwnd.get(), &fr, 1);
                    if notify == EN_SETFOCUS {
                        self.update_suggestions();
                    } else {
                        // decide once the focus has landed (a click in the tag list must not close it first)
                        PostMessageW(self.hwnd.get(), WM_SUGGEST_CHECK, 0, 0);
                    }
                }
            }
            ID_FMODE => self.set_search_mode(!self.tags_mode.get(), true),
            ID_SUGGEST => {
                if notify == LBN_SELCHANGE {
                    let i = SendMessageW(self.suggest.get(), LB_GETCURSEL, 0, 0);
                    if i >= 0 {
                        self.apply_suggestion(i as usize);
                    }
                } else if notify == LBN_KILLFOCUS {
                    PostMessageW(self.hwnd.get(), WM_SUGGEST_CHECK, 0, 0);
                }
            }
            ID_FKIND => self.kind_menu(),
            ID_FCLEAR => self.clear_filter(),
            2 /* IDCANCEL: Esc */ => {
                if GetFocus() == self.ctl.get().filter {
                    self.clear_filter();
                }
            }
            ID_EXPORT => self.export_json(),
            ID_IMPORT => self.import_json(),
            ID_STARS => self.sync_stars(),
            1 /* IDOK: Enter */ => {
                let f = GetFocus();
                if f == self.ctl.get().entry {
                    self.add_project();
                } else if f == self.ctl.get().filter {
                    // Enter in the search box: done typing, go to the list
                    self.hide_suggestions();
                    SetFocus(self.ctl.get().list);
                }
            }
            _ => {
                let _ = notify;
            }
        }
    }

    fn apply_pending_rename(&self) {
        let pending = self.pending_rename.borrow_mut().take();
        if let Some((key, text)) = pending {
            let msg = {
                let mut d = self.data.borrow_mut();
                d.projects.iter_mut().find(|p| project_key(p) == key).and_then(|p| apply_rename(p, &text))
            };
            if let Some(m) = msg {
                self.persist();
                self.render();
                self.set_status(&m);
            }
        }
    }

    unsafe fn on_dpi_changed(&self, new_dpi: u32, rect: *const RECT) {
        self.dpi.set(new_dpi);
        let r = &*rect;
        SetWindowPos(self.hwnd.get(), null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        self.make_fonts();
        self.apply_fonts();
        self.layout();
    }
}

fn post_job(target: usize, job: Job) {
    let raw = Box::into_raw(Box::new(job));
    unsafe {
        if PostMessageW(target as HWND, WM_JOB, 0, raw as isize) == 0 {
            drop(Box::from_raw(raw));
        }
    }
}

const BUTTONS: [(i32, u16, &str); 12] = [
    (ID_FMODE, G_SEARCH, ""),
    (ID_FKIND, G_FILTER, ""),
    (ID_FCLEAR, G_CLEAR, "Clear"),
    (ID_ADD, G_PLUS, "Add project"),
    (ID_CHECK, G_REFRESH, "Check for updates"),
    (ID_SEEN, G_EYE, "Mark as seen"),
    (ID_OPEN, G_OPEN, "Release page"),
    (ID_REPO, side::G_GLOBE, "Repository"),
    (ID_EDITTAGS, G_TAG, "Edit tags"),
    (ID_PNOTES, G_NOTES, "Load release notes"),
    (ID_REMOVE, G_TRASH, "Remove"),
    (ID_STOP, G_STOP, "Stop"),
];

pub unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ap = APP.load(Ordering::SeqCst);
    if ap.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let app = &*ap;
    if app.hwnd.get().is_null() && msg != WM_NCCREATE && msg != WM_CREATE && msg != WM_GETMINMAXINFO && msg != WM_NCCALCSIZE {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    match msg {
        WM_CREATE => {
            app.on_create(hwnd);
            0
        }
        WM_SIZE => {
            app.hide_pencil();
            app.hide_suggestions();
            if wp != SIZE_MINIMIZED as usize {
                app.layout();
            } else if app.data.borrow().settings.tray && app.tray_on.get() {
                ShowWindow(hwnd, SW_HIDE); // minimized to the notification area
            }
            0
        }
        WM_GETMINMAXINFO => {
            if !app.hwnd.get().is_null() {
                let mm = &mut *(lp as *mut MINMAXINFO);
                let (mw, mh) = app.min_track();
                mm.ptMinTrackSize.x = mw;
                mm.ptMinTrackSize.y = mh;
            }
            0
        }
        WM_ERASEBKGND => {
            // Everything this window paints itself (sidebar, header, cards, panel, boxes, progress)
            // is drawn into an off-screen bitmap first and copied in one go: painted straight onto
            // the screen, each hover repaint of the sidebar would flash the light background first.
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let screen = wp as HDC;
            let mut clip: RECT = std::mem::zeroed();
            if GetClipBox(screen, &mut clip) == 0 || clip.right <= clip.left || clip.bottom <= clip.top {
                clip = rc;
            }
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, (clip.right - clip.left).max(1), (clip.bottom - clip.top).max(1));
            let old_bmp = SelectObject(mem, bmp as HGDIOBJ);
            // draw in window coordinates; only the clip box lands in the bitmap
            SetViewportOrgEx(mem, -clip.left, -clip.top, null_mut());
            let hdc = mem;
            FillRect(hdc, &rc, app.brushes.get().bg);
            app.draw_side(hdc);
            app.draw_header(hdc);
            // the card around the list
            let card = app.list_card.get();
            if card.right > card.left {
                let p = app.pal();
                app.fill_round(hdc, card, app.s(12), p.field, Some(p.line));
            }
            app.draw_panel(hdc);
            let c = app.ctl.get();
            for (fr, edit) in [(app.entry_frame.get(), c.entry), (app.filter_frame.get(), c.filter)] {
                if fr.right > fr.left {
                    let p = app.pal();
                    let focused = GetFocus() == edit;
                    let fill = CreateSolidBrush(p.field);
                    let pen = CreatePen(PS_SOLID, 1, if focused { p.sel_line } else { p.border });
                    let (ob, op) = (SelectObject(hdc, fill as HGDIOBJ), SelectObject(hdc, pen as HGDIOBJ));
                    let e = app.s(8);
                    RoundRect(hdc, fr.left, fr.top, fr.right, fr.bottom, e, e);
                    SelectObject(hdc, ob);
                    SelectObject(hdc, op);
                    DeleteObject(fill as HGDIOBJ);
                    DeleteObject(pen as HGDIOBJ);
                }
            }
            app.draw_progress(hdc);
            SetViewportOrgEx(mem, 0, 0, null_mut());
            BitBlt(screen, clip.left, clip.top, clip.right - clip.left, clip.bottom - clip.top, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bmp);
            DeleteObject(bmp as HGDIOBJ);
            DeleteDC(mem);
            1
        }
        WM_LBUTTONDOWN => {
            // a click in the frame but outside the edit still focuses the edit
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let c = app.ctl.get();
            // a click anywhere outside the two text boxes leaves them (the list takes the focus)
            let in_box = [app.entry_frame.get(), app.filter_frame.get()].iter().any(|fr| x >= fr.left && x < fr.right && y >= fr.top && y < fr.bottom);
            if !in_box {
                let f = GetFocus();
                if f == c.filter || f == c.entry {
                    app.hide_suggestions();
                    SetFocus(c.list);
                }
            }
            if let Some((_, s)) = app.side_at(x, y) {
                app.side_click(s);
                return 0;
            }
            for (fr, edit) in [(app.entry_frame.get(), c.entry), (app.filter_frame.get(), c.filter)] {
                if x >= fr.left && x < fr.right && y >= fr.top && y < fr.bottom {
                    SetFocus(edit);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            app.side_mouse(x, y);
            0
        }
        WM_MOUSELEAVE => {
            app.side_mouse(-1, -1);
            0
        }
        WM_CTLCOLORSTATIC if lp as HWND == app.notes_edit.get() => {
            // the read-only notes box: panel colours
            let p = app.pal();
            SetTextColor(wp as HDC, mix(p.fg, p.field, 0.1));
            SetBkColor(wp as HDC, p.field);
            app.brushes.get().field as LRESULT
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let p = app.pal();
            SetTextColor(wp as HDC, if lp as HWND == app.ctl.get().fcount { p.sub_fg } else { p.fg });
            SetBkColor(wp as HDC, p.bg);
            app.brushes.get().bg as LRESULT
        }
        WM_CTLCOLOREDIT => {
            let p = app.pal();
            SetTextColor(wp as HDC, p.fg);
            SetBkColor(wp as HDC, p.field);
            app.brushes.get().field as LRESULT
        }
        WM_DRAWITEM => {
            let dis = &*(lp as *const DRAWITEMSTRUCT);
            if dis.CtlType == ODT_LISTBOX {
                app.draw_suggestion(dis);
            } else {
                app.draw_button(dis);
            }
            1
        }
        WM_CTLCOLORLISTBOX => app.brushes.get().field as LRESULT,
        WM_SUGGEST_CHECK => {
            let f = GetFocus();
            if f != app.ctl.get().filter && f != app.suggest.get() {
                app.hide_suggestions();
            }
            0
        }
        WM_NOTIFY => app.on_notify(lp as *const NMHDR),
        WM_COMMAND => {
            app.on_command(loword(wp) as i32, hiword(wp), lp as HWND);
            0
        }
        WM_CONTEXTMENU => {
            if wp as HWND == hwnd && lp != -1 {
                // right click on a tab
                let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
                let screen = pt;
                ScreenToClient(hwnd, &mut pt);
                match app.side_at(pt.x, pt.y) {
                    Some((_, Side::Tab(name))) => {
                        app.tab_menu(&name, screen.x, screen.y);
                        return 0;
                    }
                    Some((_, Side::Tag(tag))) => {
                        app.side_tag_menu(&tag, screen.x, screen.y);
                        return 0;
                    }
                    _ => {}
                }
            }
            if wp as HWND == app.ctl.get().status {
                let (mut x, mut y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
                if lp == -1 {
                    let mut pt: POINT = std::mem::zeroed();
                    GetCursorPos(&mut pt);
                    x = pt.x;
                    y = pt.y;
                }
                let menu = CreatePopupMenu();
                AppendMenuW(menu, MF_STRING, M_COPY as usize, w("Copy").as_ptr());
                let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, x, y, 0, hwnd, null());
                DestroyMenu(menu);
                app.run_menu_command(cmd as u32);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_SETCURSOR => {
            // hand cursor over the rename pencil, like a link
            let pc = app.pencil.get();
            if !pc.is_null() && wp as HWND == pc {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            if wp as HWND == hwnd && (lp & 0xFFFF) as u32 == HTCLIENT {
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                if app.side_at(pt.x, pt.y).is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_DPICHANGED => {
            app.on_dpi_changed(hiword(wp), lp as *const RECT);
            0
        }
        WM_JOB => {
            let job = Box::from_raw(lp as *mut Job);
            app.on_job(*job);
            0
        }
        WM_RELAYOUT => {
            app.apply_columns();
            0
        }
        WM_TIMER if wp == TIMER_FILTER => {
            KillTimer(hwnd, TIMER_FILTER);
            app.render();
            0
        }
        WM_TIMER if wp == TIMER_PROGRESS => {
            app.anim.set(app.anim.get().wrapping_add(1));
            app.redraw_progress();
            0
        }
        WM_TIMER if wp == TIMER_PENCIL => {
            app.pencil_tick();
            0
        }
        WM_TIMER if wp == TIMER_AUTO => {
            app.auto_tick();
            0
        }
        WM_TIMER if wp == TIMER_RESUME => {
            app.resume_tick();
            0
        }
        WM_TRAY => {
            app.on_tray(lp);
            0
        }
        m if m != 0 && m == app.taskbar_created.get() => {
            // Explorer restarted: the notification-area icon is gone, add it again
            app.tray_on.set(false);
            app.update_tray();
            0
        }
        WM_TRACKED => {
            app.after_track();
            0
        }
        WM_RENAMED => {
            app.apply_pending_rename();
            0
        }
        WM_STARTUP => {
            app.after_load();
            app.taskbar_created.set(RegisterWindowMessageW(w("TaskbarCreated").as_ptr()));
            app.update_tray();
            SetTimer(hwnd, TIMER_AUTO, 60_000, None);
            if app.data.borrow().settings.check_on_launch {
                app.startup_refresh();
            } else {
                app.startup_status();
                app.schedule_resume(); // projects a rate limit left unchecked last time
            }
            0
        }
        WM_CLOSE => {
            app.save_window_state();
            if app.data.borrow().settings.tray && app.tray_on.get() && !app.quitting.get() {
                app.hide_to_tray(); // keeps running in the notification area
                return 0;
            }
            app.net.save_cache(&app.cache_path);
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            app.remove_tray();
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn monitor_cb(hmon: HMONITOR, _hdc: HDC, _rc: *mut RECT, lp: LPARAM) -> i32 {
    let out = &mut *(lp as *mut Vec<(i32, i32, i32, i32)>);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(hmon, &mut mi) != 0 {
        let r = mi.rcWork;
        if mi.dwFlags & MONITORINFOF_PRIMARY != 0 {
            out.insert(0, (r.left, r.top, r.right, r.bottom));
        } else {
            out.push((r.left, r.top, r.right, r.bottom));
        }
    }
    1
}

/// Work areas of all monitors (left, top, right, bottom); the primary monitor comes first.
fn monitor_areas() -> Vec<(i32, i32, i32, i32)> {
    let mut v: Vec<(i32, i32, i32, i32)> = Vec::new();
    unsafe {
        EnumDisplayMonitors(null_mut(), null(), Some(monitor_cb), &mut v as *mut Vec<(i32, i32, i32, i32)> as LPARAM);
    }
    v
}

/// Subclass of the list view: tells the app where the mouse is (hover pencil) and hides the pencil
/// while the list scrolls.
unsafe extern "system" fn list_sub(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let ap = APP.load(Ordering::SeqCst);
    if !ap.is_null() {
        let app = &*ap;
        match msg {
            WM_MOUSEMOVE => {
                let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
                app.list_mouse_move(x, y);
                app.update_chip_hover(Some((x, y)));
            }
            WM_MOUSELEAVE => app.update_chip_hover(None),
            WM_LBUTTONDOWN => {
                app.hide_pencil();
                // a click on a tag pill filters by that tag (Ctrl / Shift clicks only select, as usual)
                let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
                let modifier = GetKeyState(VK_CONTROL as i32) < 0 || GetKeyState(VK_SHIFT as i32) < 0;
                if let Some((row, hit)) = if modifier { None } else { app.chip_hit(x, y) } {
                    let r = windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wp, lp); // select the row first
                    app.chip_clicked(row, hit);
                    return r;
                }
            }
            WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                ScreenToClient(hwnd, &mut pt);
                if app.chip_hit(pt.x, pt.y).is_some() {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
            WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL | WM_KEYDOWN => app.hide_pencil(),
            _ => {}
        }
    }
    windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wp, lp)
}

/// Subclass of the list's header: we paint it ourselves (dark / light colours, bold text, sort arrow).
/// The Stop button: tracks the mouse so it can be drawn red while hovered.
unsafe extern "system" fn stop_sub(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let ap = APP.load(Ordering::SeqCst);
    if !ap.is_null() {
        let app = &*ap;
        match msg {
            WM_MOUSEMOVE if !app.stop_hot.get() => {
                app.stop_hot.set(true);
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_MOUSELEAVE => {
                app.stop_hot.set(false);
                InvalidateRect(hwnd, null(), 0);
            }
            _ => {}
        }
    }
    windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wp, lp)
}

unsafe extern "system" fn header_sub(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let ap = APP.load(Ordering::SeqCst);
    if !ap.is_null() {
        let app = &*ap;
        match msg {
            WM_PAINT => {
                app.header_paint(hwnd);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                InvalidateRect(hwnd, null(), 0);
            }
            WM_MOUSELEAVE | WM_LBUTTONUP => {
                InvalidateRect(hwnd, null(), 0);
            }
            _ => {}
        }
    }
    windows_sys::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wp, lp)
}
