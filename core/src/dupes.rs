//! Renamed repositories and possible duplicates. No Windows code here (unit-tested in tests.rs).
//!
//! * A GitHub repository that was renamed or moved keeps working through a redirect, and its
//!   release links then point at the new address. `fix_renames` updates such projects to the new
//!   address, unless that address is already in the list (then the two are duplicates).
//! * `find_duplicates` groups projects that look like the same thing: the same repository name
//!   under different owners (forks, re-uploads), the same description, or a project whose release
//!   link points at another listed project. Pairs the user marked "Not duplicates" are skipped.

use crate::*;
use serde_json::Value;

pub const MAX_DUP_IGNORED: usize = 5000;
/// Descriptions shorter than this are too generic to call two projects the same.
const MIN_SAME_DESCRIPTION: usize = 30;

/// How a "Not duplicates" pair is stored: the two keys, sorted, joined by "|".
pub fn dup_pair(a: &str, b: &str) -> String {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    if a <= b { format!("{}|{}", a, b) } else { format!("{}|{}", b, a) }
}

/// "Not duplicates" pairs from untrusted JSON.
pub fn normalize_dup_ignored(raw: Option<&Value>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    raw.and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .filter_map(|s| s.split_once('|').map(|(a, b)| dup_pair(a.trim(), b.trim())))
                .filter(|s| s.len() <= 600 && !s.starts_with('|') && !s.ends_with('|') && seen.insert(s.clone()))
                .take(MAX_DUP_IGNORED)
                .collect()
        })
        .unwrap_or_default()
}

/// Remember that every two of `keys` are not duplicates. Returns how many pairs were new.
pub fn ignore_duplicates(ignored: &mut Vec<String>, keys: &[String]) -> usize {
    let mut n = 0;
    for (i, a) in keys.iter().enumerate() {
        for b in &keys[i + 1..] {
            let pair = dup_pair(a, b);
            if !ignored.contains(&pair) && ignored.len() < MAX_DUP_IGNORED {
                ignored.push(pair);
                n += 1;
            }
        }
    }
    n
}

/// For a GitHub project whose latest release link lives under another owner/repo (the repository
/// was renamed or moved): that owner/repo. Case-only differences do not count.
pub fn renamed_target(p: &Project) -> Option<(String, String)> {
    if p.host.as_deref().is_some_and(|h| !h.is_empty()) {
        return None;
    }
    let url = &p.latest.as_ref()?.url;
    let rest = url.strip_prefix("https://github.com/")?;
    let mut segs = rest.split('/');
    let (owner, repo) = (segs.next()?, segs.next()?);
    if !valid_name(owner) || !valid_name(repo) || repo.ends_with(".git") {
        return None;
    }
    if owner.eq_ignore_ascii_case(&p.owner) && repo.eq_ignore_ascii_case(&p.repo) {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

/// Move renamed GitHub projects to their new address (see `renamed_target`). A project whose new
/// address is already listed is left alone (it shows up as a duplicate instead). Returns
/// (old owner/repo, new owner/repo) for every project that was moved.
pub fn fix_renames(projects: &mut [Project]) -> Vec<(String, String)> {
    let mut keys: std::collections::HashSet<String> = projects.iter().map(project_key).collect();
    let mut moved = Vec::new();
    for p in projects.iter_mut() {
        let (owner, repo) = match renamed_target(p) {
            Some(t) => t,
            None => continue,
        };
        let new_key = format!("{}/{}", owner, repo).to_lowercase();
        if keys.contains(&new_key) {
            continue;
        }
        let old = format!("{}/{}", p.owner, p.repo);
        keys.remove(&project_key(p));
        keys.insert(new_key);
        if p.title.eq_ignore_ascii_case(&p.repo) {
            p.title = repo.clone();
        }
        p.owner = owner;
        p.repo = repo;
        p.html_url = repo_page(p);
        moved.push((old, format!("{}/{}", p.owner, p.repo)));
    }
    moved
}

fn same_description_key(p: &Project) -> Option<String> {
    let d = p.description.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if d.chars().count() >= MIN_SAME_DESCRIPTION && d != NO_DESCRIPTION.to_lowercase() { Some(d) } else { None }
}

/// Groups of possible duplicates (project indices, each group sorted, groups in list order).
pub fn find_duplicates(projects: &[Project], ignored: &[String]) -> Vec<Vec<usize>> {
    let n = projects.len();
    let keys: Vec<String> = projects.iter().map(project_key).collect();
    let ignored: std::collections::HashSet<&str> = ignored.iter().map(|s| s.as_str()).collect();
    let mut parent: Vec<usize> = (0..n).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let join = |a: usize, b: usize, parent: &mut Vec<usize>| {
        if a == b || ignored.contains(dup_pair(&keys[a], &keys[b]).as_str()) {
            return;
        }
        let (ra, rb) = (root(parent, a), root(parent, b));
        if ra != rb {
            parent[ra.max(rb)] = ra.min(rb);
        }
    };
    let mut by_name: std::collections::HashMap<String, Vec<usize>> = Default::default();
    let mut by_desc: std::collections::HashMap<String, Vec<usize>> = Default::default();
    let by_key: std::collections::HashMap<&str, usize> = keys.iter().enumerate().map(|(i, k)| (k.as_str(), i)).collect();
    for (i, p) in projects.iter().enumerate() {
        by_name.entry(p.repo.to_lowercase()).or_default().push(i);
        if let Some(d) = same_description_key(p) {
            by_desc.entry(d).or_default().push(i);
        }
        if let Some((o, r)) = renamed_target(p) {
            if let Some(&j) = by_key.get(format!("{}/{}", o, r).to_lowercase().as_str()) {
                join(i, j, &mut parent);
            }
        }
    }
    for group in by_name.values().chain(by_desc.values()) {
        for (x, &a) in group.iter().enumerate() {
            for &b in &group[x + 1..] {
                join(a, b, &mut parent);
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..n {
        let r = root(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// The list order for the "Possible duplicates" view: each group together, groups and their
/// members in the order of `order` (the current sort).
pub fn duplicate_order(groups: &[Vec<usize>], order: &[usize]) -> Vec<usize> {
    let pos: std::collections::HashMap<usize, usize> = order.iter().enumerate().map(|(p, &i)| (i, p)).collect();
    let at = |i: &usize| pos.get(i).copied().unwrap_or(usize::MAX);
    let mut gs: Vec<Vec<usize>> = groups.to_vec();
    for g in gs.iter_mut() {
        g.sort_by_key(at);
    }
    gs.sort_by_key(|g| g.first().map(at).unwrap_or(usize::MAX));
    gs.into_iter().flatten().collect()
}

/// Which of `members` (indices into `projects`) to keep when merging: one that works (a release,
/// no error), then the newest release, then the one the others' release links point at (a renamed
/// repository), then a favorite, then the one with the most tags, then the first.
pub fn pick_keeper(projects: &[Project], members: &[usize]) -> usize {
    let targets: std::collections::HashSet<String> = members.iter().filter_map(|&i| renamed_target(&projects[i])).map(|(o, r)| format!("{}/{}", o, r).to_lowercase()).collect();
    *members
        .iter()
        .enumerate()
        .max_by(|(ia, &a), (ib, &b)| {
            let score = |i: usize| {
                let p = &projects[i];
                (
                    p.latest.is_some() && p.error.is_none(),
                    p.latest.as_ref().map(|l| l.published_at.clone()).unwrap_or_default(),
                    targets.contains(&project_key(p)),
                    p.favorite,
                    p.tags.len(),
                )
            };
            score(a).cmp(&score(b)).then(ib.cmp(ia)) // ties: the earlier one
        })
        .map(|(_, i)| i)
        .unwrap_or(&members[0])
}

/// Merge the projects with these keys into one (see `pick_keeper`): the kept one gets every tag,
/// is a favorite if any was, keeps a custom name (its own, else the first other one), and counts as
/// added by hand if any was (a star sync never removes it then). The others are removed.
/// Returns (kept owner/repo, removed owner/repo) or None if fewer than two of the keys are listed.
pub fn merge_duplicates(projects: &mut Vec<Project>, keys: &[String]) -> Option<(String, Vec<String>)> {
    merge_duplicates_keeping(projects, keys, None)
}

/// Like `merge_duplicates`, keeping the project with key `keep` when it is one of them.
pub fn merge_duplicates_keeping(projects: &mut Vec<Project>, keys: &[String], keep: Option<&str>) -> Option<(String, Vec<String>)> {
    let keys: Vec<String> = keys.iter().map(|k| k.to_lowercase()).collect();
    let members: Vec<usize> = (0..projects.len()).filter(|&i| keys.contains(&project_key(&projects[i]))).collect();
    if members.len() < 2 {
        return None;
    }
    let chosen = keep.map(|k| k.to_lowercase()).and_then(|k| members.iter().copied().find(|&i| project_key(&projects[i]) == k));
    let keep = chosen.unwrap_or_else(|| pick_keeper(projects, &members));
    let others: Vec<usize> = members.iter().copied().filter(|&i| i != keep).collect();
    let tags = clean_tags(members.iter().flat_map(|&i| projects[i].tags.iter()).map(|t| t.as_str()));
    let favorite = members.iter().any(|&i| projects[i].favorite);
    let by_hand = members.iter().any(|&i| !projects[i].starred);
    let custom = projects[keep].custom_name.clone().or_else(|| others.iter().find_map(|&i| projects[i].custom_name.clone()));
    let tab = projects[keep].tab.clone().or_else(|| others.iter().find_map(|&i| projects[i].tab.clone()));
    let topics = if projects[keep].topics.is_empty() { others.iter().map(|&i| projects[i].topics.clone()).find(|t| !t.is_empty()).unwrap_or_default() } else { projects[keep].topics.clone() };
    let removed: Vec<String> = others.iter().map(|&i| format!("{}/{}", projects[i].owner, projects[i].repo)).collect();
    {
        let k = &mut projects[keep];
        k.tags = tags;
        k.favorite = favorite;
        k.starred = !by_hand;
        k.custom_name = custom;
        k.topics = topics;
        k.tab = tab;
    }
    let kept = format!("{}/{}", projects[keep].owner, projects[keep].repo);
    let drop: std::collections::HashSet<String> = others.iter().map(|&i| project_key(&projects[i])).collect();
    projects.retain(|p| !drop.contains(&project_key(p)));
    Some((kept, removed))
}
