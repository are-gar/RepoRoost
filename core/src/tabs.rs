//! Tabs: named, coloured groups of projects. No Windows code here (unit-tested in tests.rs).
//!
//! The list always has a built-in "Main" tab (tab name "") holding every project that is not in one
//! of the user's own tabs: new projects land there, and a project moved into another tab leaves it.
//! The user's tabs come after it; a project is in at most one tab (`Project::tab`, the tab's name;
//! None = Main) and can be moved between them. Checking for updates checks the current tab.
//!
//! Tabs are referred to by name (any case), like tags, so an exported file can be merged into
//! another list: tabs with the same name become one.

use crate::*;
use serde::Serialize;
use serde_json::Value;

pub const MAX_TABS: usize = 20;
/// The built-in tab: the projects that are in none of the user's tabs.
pub const MAIN_TAB: &str = "Main";
/// The name the built-in tab had before 1.2.0; still reserved, so a file saved now cannot give an
/// older version a tab it would drop (taking its projects out of it).
const OLD_MAIN_TAB: &str = "All";

/// Fill colours of tabs (0xRRGGBB) by palette slot, in the order of TAG_COLOR_NAMES. Tabs are
/// filled with their colour and carry white text, so these are deeper shades than the tag pills:
/// every one has a contrast of at least 4.5:1 with white (checked in tests.rs).
pub const TAB_COLORS: [u32; 12] = [
    0x1E7B34, // green
    0x8A5300, // amber
    0x1F5FAD, // blue
    0x6B3FA0, // purple
    0xB3261E, // red
    0x0F6E68, // teal
    0xA84B0C, // orange
    0x5A6270, // grey
    0x6F6000, // yellow
    0xA3266B, // pink
    0x3F4AA8, // indigo
    0x6D4426, // brown
];
/// Fill colour of the built-in "Main" tab (slate; white text too).
pub const MAIN_TAB_COLOR: u32 = 0x4A5568;

/// Fill colour (0xRRGGBB) of a tab with palette slot `slot`.
pub fn tab_rgb(slot: usize) -> u32 {
    TAB_COLORS[slot % TAB_COLORS.len()]
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tab {
    pub name: String,
    /// Palette slot (see TAG_COLOR_NAMES; the GUIs hold the actual colours, the same as tag pills).
    pub color: usize,
}

/// A tab name as stored: like a tag (one line, no commas, at most MAX_TAG_LEN characters). "Main"
/// (and the old "All") are reserved for the built-in tab. "" if nothing usable is left.
pub fn clean_tab_name(s: &str) -> String {
    let n = clean_tag(s);
    if n.eq_ignore_ascii_case(MAIN_TAB) || n.eq_ignore_ascii_case(OLD_MAIN_TAB) { String::new() } else { n }
}

/// Index of the tab with this name (any case).
pub fn find_tab(tabs: &[Tab], name: &str) -> Option<usize> {
    let n = name.trim().to_lowercase();
    tabs.iter().position(|t| t.name.to_lowercase() == n)
}

/// The first palette slot no tab uses yet (so new tabs get distinct colours).
fn next_color(tabs: &[Tab]) -> usize {
    (0..TAG_COLOR_NAMES.len()).find(|c| !tabs.iter().any(|t| t.color == *c)).unwrap_or(tabs.len() % TAG_COLOR_NAMES.len())
}

/// Tabs from untrusted JSON (`settings.tabs` or an export's `tabs`); bad entries and repeated names
/// are dropped, unknown colours get a free one.
pub fn normalize_tabs(raw: Option<&Value>) -> Vec<Tab> {
    let mut out: Vec<Tab> = Vec::new();
    for t in raw.and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
        if out.len() >= MAX_TABS {
            break;
        }
        let name = clean_tab_name(t.get("name").and_then(|v| v.as_str()).unwrap_or(""));
        if name.is_empty() || find_tab(&out, &name).is_some() {
            continue;
        }
        let color = match t.get("color").and_then(|v| v.as_u64()) {
            Some(c) if (c as usize) < TAG_COLOR_NAMES.len() => c as usize,
            _ => next_color(&out),
        };
        out.push(Tab { name, color });
    }
    out
}

/// Is project `p` shown in tab `tab` ("" = Main: the projects in none of the user's tabs)?
pub fn in_tab(p: &Project, tab: &str) -> bool {
    match p.tab.as_deref() {
        None => tab.is_empty(),
        Some(t) => t.eq_ignore_ascii_case(tab),
    }
}

/// Keys of the projects in tab `tab` ("" = Main).
pub fn tab_keys(projects: &[Project], tab: &str) -> Vec<String> {
    projects.iter().filter(|p| in_tab(p, tab)).map(project_key).collect()
}

/// (projects, updates) for "Main" first, then for each tab in order.
pub fn tab_stats(projects: &[Project], tabs: &[Tab]) -> Vec<(usize, usize)> {
    std::iter::once("").chain(tabs.iter().map(|t| t.name.as_str()))
        .map(|name| {
            let mine = projects.iter().filter(|p| in_tab(p, name));
            let (mut n, mut u) = (0, 0);
            for p in mine {
                n += 1;
                if has_update(p) {
                    u += 1;
                }
            }
            (n, u)
        })
        .collect()
}

fn reserved_msg() -> String {
    format!("Type a name for the tab (\"{}\" is taken by the built-in tab).", MAIN_TAB)
}

/// Add a tab. Ok(its cleaned name) or Err(why not).
pub fn add_tab(tabs: &mut Vec<Tab>, name: &str) -> Result<String, String> {
    let name = clean_tab_name(name);
    if name.is_empty() {
        return Err(reserved_msg());
    }
    if find_tab(tabs, &name).is_some() {
        return Err(format!("There is already a tab called \"{}\".", name));
    }
    if tabs.len() >= MAX_TABS {
        return Err(format!("You can have up to {} tabs.", MAX_TABS));
    }
    let color = next_color(tabs);
    tabs.push(Tab { name: name.clone(), color });
    Ok(name)
}

/// Rename a tab; its projects follow. Ok(the cleaned new name) or Err(why not).
pub fn rename_tab(tabs: &mut [Tab], projects: &mut [Project], old: &str, new: &str) -> Result<String, String> {
    let i = find_tab(tabs, old).ok_or_else(|| "That tab no longer exists.".to_string())?;
    let new = clean_tab_name(new);
    if new.is_empty() {
        return Err(reserved_msg());
    }
    if find_tab(tabs, &new).is_some_and(|j| j != i) {
        return Err(format!("There is already a tab called \"{}\".", new));
    }
    let before = tabs[i].name.clone();
    tabs[i].name = new.clone();
    for p in projects.iter_mut() {
        if p.tab.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&before)) {
            p.tab = Some(new.clone());
        }
    }
    Ok(new)
}

/// Delete a tab. Its projects are not deleted: they go back to Main. Returns how
/// many projects were in it.
pub fn delete_tab(tabs: &mut Vec<Tab>, projects: &mut [Project], name: &str) -> usize {
    let Some(i) = find_tab(tabs, name) else { return 0 };
    let gone = tabs.remove(i).name;
    let mut n = 0;
    for p in projects.iter_mut() {
        if p.tab.as_deref().is_some_and(|t| t.eq_ignore_ascii_case(&gone)) {
            p.tab = None;
            n += 1;
        }
    }
    n
}

pub fn set_tab_color(tabs: &mut [Tab], name: &str, color: usize) {
    if let Some(i) = find_tab(tabs, name) {
        tabs[i].color = color % TAG_COLOR_NAMES.len();
    }
}

/// Move a tab one place left (`delta` < 0) or right. Returns true if it moved.
pub fn shift_tab(tabs: &mut [Tab], name: &str, delta: isize) -> bool {
    let Some(i) = find_tab(tabs, name) else { return false };
    let j = i as isize + delta;
    if j < 0 || j as usize >= tabs.len() {
        return false;
    }
    tabs.swap(i, j as usize);
    true
}

/// Put the projects with these keys in tab `tab` ("" = Main). Returns how many moved.
pub fn move_to_tab(projects: &mut [Project], tabs: &[Tab], keys: &[String], tab: &str) -> usize {
    let target = if tab.is_empty() {
        None
    } else {
        match find_tab(tabs, tab) {
            Some(i) => Some(tabs[i].name.clone()),
            None => return 0,
        }
    };
    let mut n = 0;
    for p in projects.iter_mut() {
        if keys.contains(&project_key(p)) && p.tab != target {
            p.tab = target.clone();
            n += 1;
        }
    }
    n
}

/// Make projects and tabs agree: a project naming a tab that does not exist gets that tab created
/// (while there is room; otherwise it leaves the tab), and every project spells its tab like the
/// tab does. Returns how many tabs were created.
pub fn reconcile_tabs(tabs: &mut Vec<Tab>, projects: &mut [Project]) -> usize {
    let mut created = 0;
    for p in projects.iter_mut() {
        let Some(t) = p.tab.clone() else { continue };
        match find_tab(tabs, &t) {
            Some(i) => p.tab = Some(tabs[i].name.clone()),
            None => match add_tab(tabs, &t) {
                Ok(name) => {
                    created += 1;
                    p.tab = Some(name);
                }
                Err(_) => p.tab = None,
            },
        }
    }
    created
}

/// Tabs carried by an imported file: `tabs` of an export, or `settings.tabs` of a whole projects.json.
pub fn parse_import_tabs(raw: &Value) -> Vec<Tab> {
    match raw.get("tabs") {
        Some(t) => normalize_tabs(Some(t)),
        None => normalize_tabs(raw.get("settings").and_then(|s| s.get("tabs"))),
    }
}

/// Add the incoming tabs that are not here yet (same name, any case = the same tab; its colour here
/// is kept). Returns how many were added.
pub fn merge_tabs(mine: &mut Vec<Tab>, incoming: &[Tab]) -> usize {
    let mut n = 0;
    for t in incoming {
        if find_tab(mine, &t.name).is_none() && mine.len() < MAX_TABS {
            mine.push(t.clone());
            n += 1;
        }
    }
    n
}
