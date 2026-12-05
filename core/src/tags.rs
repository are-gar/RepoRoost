//! Tags: cleaning, searching, editing, renaming and colours of the user-defined project tags,
//! and the arithmetic of drawing them as pills. No Windows code here (unit-tested in tests.rs).

use crate::*;
use serde_json::Value;

/// `tag` must already be lowercase.
pub(crate) fn has_tag(p: &Project, tag: &str) -> bool {
    p.tags.iter().any(|t| t.to_lowercase() == tag)
}

/// The comma-separated terms of a tags-only search, trimmed and lowercased; empty ones dropped.
pub fn tag_terms(query: &str) -> Vec<String> {
    query.split(',').map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()).filter(|t| !t.is_empty()).collect()
}

/// Does `p` match one term of a tags-only search? A term that is a whole tag somewhere in the list
/// (`known`, lowercase) must match that tag exactly, so "thor" does not also find "thoroughbred";
/// anything else (a tag being typed) matches every tag that contains it.
pub(crate) fn tag_term_matches(p: &Project, term: &str, known: &std::collections::HashSet<String>) -> bool {
    if known.contains(term) {
        has_tag(p, term)
    } else {
        p.tags.iter().any(|t| t.to_lowercase().contains(term))
    }
}

/// One tag: a single line, single spaces, no commas, at most MAX_TAG_LEN characters. "" if nothing is left.
pub fn clean_tag(s: &str) -> String {
    let joined = s.replace([',', ';'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    joined.chars().take(MAX_TAG_LEN).collect::<String>().trim().to_string()
}

/// Clean, drop empty ones and duplicates (any case; the first spelling wins), sort A-Z, keep MAX_TAGS.
pub fn clean_tags<'a>(raw: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for t in raw {
        let t = clean_tag(t);
        if !t.is_empty() && seen.insert(t.to_lowercase()) {
            out.push(t);
        }
    }
    out.sort_by(|a, b| (a.to_lowercase(), a).cmp(&(b.to_lowercase(), b)));
    out.truncate(MAX_TAGS);
    out
}

/// Tags typed in a box, separated by commas (or semicolons): "emulator, Windows,  tools" -> [emulator, tools, Windows].
pub fn parse_tags(text: &str) -> Vec<String> {
    clean_tags(text.split([',', ';', '\n']))
}

/// Text of the Tags column, and of the tag box: "emulator, tools".
pub fn tags_label(p: &Project) -> String {
    p.tags.join(", ")
}

/// How many colours automatic tag colours cycle through (the first ones of the palette; the GUI
/// holds the actual colours).
pub const TAG_COLORS: usize = 8;
/// Every colour a tag can be given by hand, by palette slot. The first TAG_COLORS are also the
/// automatic ones, so adding colours here never changes the colour of an existing tag.
pub const TAG_COLOR_NAMES: [&str; 12] = ["Green", "Amber", "Blue", "Purple", "Red", "Teal", "Orange", "Grey", "Yellow", "Pink", "Indigo", "Brown"];
/// At most this many picked tag colours are kept in projects.json.
pub const MAX_TAG_COLORS: usize = 5000;

/// Palette slot of a tag: the colour picked for it, else its automatic colour.
pub fn tag_slot(tag: &str, picked: &std::collections::BTreeMap<String, usize>) -> usize {
    match picked.get(&tag.to_lowercase()) {
        Some(&i) if i < TAG_COLOR_NAMES.len() => i,
        _ => tag_color(tag),
    }
}

/// Pick a colour for a tag (None = back to automatic).
pub fn set_tag_color(picked: &mut std::collections::BTreeMap<String, usize>, tag: &str, slot: Option<usize>) {
    let key = clean_tag(tag).to_lowercase();
    if key.is_empty() {
        return;
    }
    match slot {
        Some(i) if i < TAG_COLOR_NAMES.len() => {
            picked.insert(key, i);
        }
        _ => {
            picked.remove(&key);
        }
    }
}

/// A tag was renamed `old` -> `new`: its picked colour goes with it. When it was merged into a tag
/// that already existed (`merged`) and that tag has a colour of its own, that colour is kept.
pub fn move_tag_color(picked: &mut std::collections::BTreeMap<String, usize>, old: &str, new: &str, merged: bool) {
    let (old_l, new_l) = (old.to_lowercase(), clean_tag(new).to_lowercase());
    if old_l == new_l || new_l.is_empty() {
        return;
    }
    let from = picked.remove(&old_l);
    let keep_target = merged && picked.contains_key(&new_l);
    if let (Some(c), false) = (from, keep_target) {
        picked.insert(new_l, c);
    }
}

/// Clean picked tag colours from untrusted JSON: {"tag": slot}; bad entries are dropped.
pub fn normalize_tag_colors(raw: Option<&Value>) -> std::collections::BTreeMap<String, usize> {
    let mut out = std::collections::BTreeMap::new();
    if let Some(o) = raw.and_then(|v| v.as_object()) {
        for (k, v) in o.iter().take(MAX_TAG_COLORS) {
            let key = clean_tag(k).to_lowercase();
            match v.as_u64() {
                Some(i) if (i as usize) < TAG_COLOR_NAMES.len() && !key.is_empty() => {
                    out.insert(key, i as usize);
                }
                _ => {}
            }
        }
    }
    out
}

/// How much of each pixel a pill shape of `w` x `h` pixels covers, 0..=255, row by row (for
/// smooth colour swatches with transparent corners). 4 x 4 samples per pixel.
pub fn pill_coverage(w: usize, h: usize) -> Vec<u8> {
    let r = h as f64 / 2.0;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let mut hits = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let px = x as f64 + (sx as f64 + 0.5) / 4.0;
                    let py = y as f64 + (sy as f64 + 0.5) / 4.0;
                    // distance from the pill's centre line (the segment between the two end centres)
                    let cx = px.clamp(r, (w as f64 - r).max(r));
                    let (dx, dy) = (px - cx, py - r);
                    if dx * dx + dy * dy <= r * r {
                        hits += 1;
                    }
                }
            }
            out.push((hits * 255 / 16) as u8);
        }
    }
    out
}

/// Colour slot of a tag: always the same for the same tag (any case), on every PC and every start.
pub fn tag_color(tag: &str) -> usize {
    // FNV-1a: tiny, stable (unlike std's randomly seeded hasher)
    let mut h: u32 = 0x811c_9dc5;
    for b in tag.to_lowercase().bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h as usize % TAG_COLORS
}

/// Where to put the top of a text line so its capital letters sit in the middle of a pill.
/// `cap_top` / `cap_bottom` are the first and last pixel rows of a capital's ink, counted from the
/// top of the line (measured from the real font). Centring the whole line box instead (what
/// DT_VCENTER does) leaves the letters low, because a font reserves more room above capitals than
/// below them. A half-pixel remainder goes up, which reads as centred.
pub fn pill_text_top(chip_top: i32, chip_h: i32, cap_top: i32, cap_bottom: i32) -> i32 {
    chip_top + (chip_h - (cap_top + cap_bottom + 1)).div_euclid(2)
}

/// First and last row (top to bottom) for which `inked(row)` is true; None if no row has ink.
pub fn ink_rows(rows: i32, inked: impl Fn(i32) -> bool) -> Option<(i32, i32)> {
    let first = (0..rows).find(|&y| inked(y))?;
    let last = (0..rows).rev().find(|&y| inked(y))?;
    Some((first, last))
}

/// Text shown after the chips when some tags do not fit: "+2 more".
pub fn more_label(hidden: usize) -> String {
    format!("+{} more", hidden)
}

/// How many tag chips (from the left) fit in `avail` pixels. `widths` are the chip widths, `gap`
/// the space between chips, and `more_w(n)` the width of the "+n more" label that must follow
/// when n chips are left out. All chips are shown when they fit without the label; otherwise as
/// many as fit together with the label (possibly 0).
pub fn fit_chips(widths: &[i32], gap: i32, avail: i32, more_w: impl Fn(usize) -> i32) -> usize {
    let n = widths.len();
    if n == 0 {
        return 0;
    }
    let all = widths.iter().sum::<i32>() + gap * (n as i32 - 1);
    if all <= avail {
        return n;
    }
    let mut used = 0;
    let mut best = 0;
    for k in 1..n {
        used += widths[k - 1] + gap;
        if used + more_w(n - k) <= avail {
            best = k;
        } else {
            break;
        }
    }
    best
}

/// Every tag in use, A-Z (any case), with how many projects carry it. The same tag in a different case counts as one.
pub fn all_tags(projects: &[Project]) -> Vec<(String, usize)> {
    let mut map: std::collections::BTreeMap<String, (String, usize)> = std::collections::BTreeMap::new();
    for p in projects {
        for t in &p.tags {
            map.entry(t.to_lowercase()).or_insert_with(|| (t.clone(), 0)).1 += 1;
        }
    }
    map.into_values().collect()
}

/// Tags offered under the search box in tags-only mode: every tag in use that contains the term
/// being typed (the text after the last comma), minus tags already typed before it.
pub fn tag_suggestions(projects: &[Project], query: &str) -> Vec<(String, usize)> {
    let (before, last) = match query.rfind(',') {
        Some(i) => (&query[..i], &query[i + 1..]),
        None => ("", query),
    };
    let done = tag_terms(before);
    let typing = last.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    all_tags(projects).into_iter().filter(|(t, _)| {
        let t = t.to_lowercase();
        t.contains(&typing) && !done.contains(&t)
    }).collect()
}

/// The search text after picking `tag` from the suggestions: the term being typed is replaced by it.
pub fn complete_tag_query(query: &str, tag: &str) -> String {
    match query.rfind(',') {
        Some(i) => format!("{}, {}", query[..i].trim_end(), tag),
        None => tag.to_string(),
    }
}

/// Rename a tag in every project: `old` (any case) becomes `new` (cleaned like any typed tag).
/// If `new` is a tag that already exists, the two are merged, and every project carrying it gets
/// the spelling typed now, so the list does not end up with "Games" and "games". Returns how many
/// projects changed (0 if `new` is empty after cleaning).
pub fn rename_tag(projects: &mut [Project], old: &str, new: &str) -> usize {
    let new = clean_tag(new);
    if new.is_empty() {
        return 0;
    }
    let (old_l, new_l) = (old.to_lowercase(), new.to_lowercase());
    let mut changed = 0;
    for p in projects.iter_mut() {
        if !has_tag(p, &old_l) && !has_tag(p, &new_l) {
            continue;
        }
        let rest = p.tags.iter().filter(|t| {
            let l = t.to_lowercase();
            l != old_l && l != new_l
        });
        let tags = clean_tags(std::iter::once(new.as_str()).chain(rest.map(|t| t.as_str())));
        if tags != p.tags {
            p.tags = tags;
            changed += 1;
        }
    }
    changed
}

/// Take a tag off every project (any case). Returns how many projects had it.
/// Take `tag` (any case) off the projects whose key is in `keys`. Returns how many changed.
pub fn remove_tag_from(projects: &mut [Project], keys: &[String], tag: &str) -> usize {
    let l = tag.to_lowercase();
    let mut n = 0;
    for p in projects.iter_mut().filter(|p| keys.contains(&project_key(p))) {
        let before = p.tags.len();
        p.tags.retain(|t| t.to_lowercase() != l);
        if p.tags.len() != before {
            n += 1;
        }
    }
    n
}

pub fn delete_tag(projects: &mut [Project], tag: &str) -> usize {
    let l = tag.to_lowercase();
    let mut n = 0;
    for p in projects.iter_mut() {
        let before = p.tags.len();
        p.tags.retain(|t| t.to_lowercase() != l);
        if p.tags.len() != before {
            n += 1;
        }
    }
    n
}

/// A tags-only search text without the terms that name `tag` (after the tag was deleted).
pub fn remove_from_query(query: &str, tag: &str) -> String {
    let l = tag.to_lowercase();
    query
        .split(',')
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty() && t.to_lowercase() != l)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Like `all_tags`, plus how many of each tag's projects have an update: (tag, projects, updates).
pub fn all_tags_with_updates(projects: &[Project]) -> Vec<(String, usize, usize)> {
    let mut map: std::collections::BTreeMap<String, (String, usize, usize)> = std::collections::BTreeMap::new();
    for p in projects {
        let up = has_update(p) as usize;
        for t in &p.tags {
            let e = map.entry(t.to_lowercase()).or_insert_with(|| (t.clone(), 0, 0));
            e.1 += 1;
            e.2 += up;
        }
    }
    map.into_values().collect()
}

/// A tags-only search text after renaming a tag: terms naming the old tag now name the new one.
pub fn rename_in_query(query: &str, old: &str, new: &str) -> String {
    let old_l = old.to_lowercase();
    let terms: Vec<String> = query
        .split(',')
        .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|t| !t.is_empty())
        .map(|t| if t.to_lowercase() == old_l { new.to_string() } else { t })
        .collect();
    terms.join(", ")
}

/// Tags that every one of `projects` has (what the tag box shows for a multi-selection).
pub fn common_tags(projects: &[&Project]) -> Vec<String> {
    let first = match projects.first() {
        Some(p) => p,
        None => return Vec::new(),
    };
    first.tags.iter().filter(|t| projects.iter().all(|p| has_tag(p, &t.to_lowercase()))).cloned().collect()
}

/// Apply the tag box to one project. `shown` is what the box started with (the tags common to the
/// selection), `typed` what it holds now: tags taken out of the box are removed, new ones added,
/// and the project's other tags are kept. For one project that simply means "the tags are now
/// `typed`". Returns true if the project's tags changed.
pub fn apply_tag_edit(p: &mut Project, shown: &[String], typed: &[String]) -> bool {
    let removed: Vec<String> = shown.iter().map(|t| t.to_lowercase()).filter(|t| !typed.iter().any(|x| x.to_lowercase() == *t)).collect();
    let kept = p.tags.iter().filter(|t| !removed.contains(&t.to_lowercase())).map(|t| t.as_str());
    // spellings typed now win over the old ones
    let new = clean_tags(typed.iter().map(|t| t.as_str()).chain(kept));
    if new == p.tags {
        return false;
    }
    p.tags = new;
    true
}
