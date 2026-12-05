//! Auto-tag rules: "projects whose name, description or topics contain one of these words get
//! these tags". Rules only ever add tags, never remove them. No Windows code here (unit-tested in
//! tests.rs).
//!
//! As text (the rules window), one rule per line:
//!
//! ```text
//! # a comment
//! Port, Games: recomp*, static recompilation, native port
//! Dual Screen: dual screen, dualscreen, ayn thor
//! ```
//!
//! Left of the first `:` are the tags, right of it the words, both separated by commas. Words match
//! whole words in any case; punctuation counts as a space ("dual screen" also finds "dual-screen");
//! a `*` at the end matches the start of a word ("recomp*" finds "recompiled").

use crate::*;
use serde::Serialize;
use serde_json::Value;

pub const MAX_RULES: usize = 200;
pub const MAX_RULE_WORDS: usize = 100;
pub const MAX_WORD_LEN: usize = 60;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TagRule {
    pub tags: Vec<String>,
    pub words: Vec<String>,
}

/// A rule word as stored: one line, lowercase, single spaces, at most MAX_WORD_LEN characters; a
/// trailing `*` is kept (and only there).
pub fn clean_word(s: &str) -> String {
    let s = s.trim();
    let star = s.ends_with('*');
    let core: String = s.trim_end_matches('*').replace('*', " ").split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let core: String = core.chars().take(MAX_WORD_LEN).collect::<String>().trim().to_string();
    if core.is_empty() {
        String::new()
    } else if star {
        core + "*"
    } else {
        core
    }
}

fn clean_rule(tags: Vec<String>, words: impl IntoIterator<Item = String>) -> Option<TagRule> {
    let mut seen = std::collections::HashSet::new();
    let words: Vec<String> = words.into_iter().map(|w| clean_word(&w)).filter(|w| !w.is_empty() && seen.insert(w.clone())).take(MAX_RULE_WORDS).collect();
    if tags.is_empty() || words.is_empty() {
        None
    } else {
        Some(TagRule { tags, words })
    }
}

/// Rules from untrusted JSON (`settings.tag_rules`); bad entries are dropped.
pub fn normalize_rules(raw: Option<&Value>) -> Vec<TagRule> {
    let list = match raw.and_then(|v| v.as_array()) {
        Some(a) => a,
        None => return Vec::new(),
    };
    let strs = |v: Option<&Value>| -> Vec<String> { v.and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).map(String::from).collect()).unwrap_or_default() };
    list.iter()
        .take(MAX_RULES)
        .filter_map(|r| {
            let o = r.as_object()?;
            let tags = clean_tags(strs(o.get("tags")).iter().map(|s| s.as_str()));
            clean_rule(tags, strs(o.get("words")))
        })
        .collect()
}

/// Rules carried by an imported file: `tag_rules` of an export, or `settings.tag_rules` of a whole
/// projects.json. Empty if the file has none (older exports).
pub fn parse_import_rules(raw: &Value) -> Vec<TagRule> {
    match raw.get("tag_rules") {
        Some(r) => normalize_rules(Some(r)),
        None => normalize_rules(raw.get("settings").and_then(|s| s.get("tag_rules"))),
    }
}

/// Merge imported rules into mine without losing any: a rule for the same tags (any case, any
/// order) gets the incoming words it lacks; other rules are added (up to MAX_RULES). Returns how
/// many rules were added or got new words.
pub fn merge_rules(mine: &mut Vec<TagRule>, incoming: &[TagRule]) -> usize {
    let key = |r: &TagRule| {
        let mut k: Vec<String> = r.tags.iter().map(|t| t.to_lowercase()).collect();
        k.sort();
        k
    };
    let mut changed = 0;
    for inc in incoming {
        if let Some(r) = mine.iter_mut().find(|r| key(r) == key(inc)) {
            let before = r.words.len();
            for w in &inc.words {
                if r.words.len() < MAX_RULE_WORDS && !r.words.contains(w) {
                    r.words.push(w.clone());
                }
            }
            if r.words.len() != before {
                changed += 1;
            }
        } else if mine.len() < MAX_RULES {
            mine.push(inc.clone());
            changed += 1;
        }
    }
    changed
}

/// Rules from the text of the rules window. Returns the rules and, per line that could not be
/// read, a message ("Line 3: ..."); blank lines and lines starting with `#` are skipped.
pub fn parse_rules_text(text: &str) -> (Vec<TagRule>, Vec<String>) {
    let mut rules = Vec::new();
    let mut errors = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (left, right) = match line.split_once(':') {
            Some(x) => x,
            None => {
                errors.push(format!("Line {}: no \":\" between the tags and the words.", n + 1));
                continue;
            }
        };
        let tags = parse_tags(left);
        if tags.is_empty() {
            errors.push(format!("Line {}: no tags before the \":\".", n + 1));
            continue;
        }
        match clean_rule(tags, right.split(',').map(String::from)) {
            Some(r) if rules.len() < MAX_RULES => rules.push(r),
            Some(_) => {
                errors.push(format!("Line {}: more than {} rules.", n + 1, MAX_RULES));
            }
            None => errors.push(format!("Line {}: no words after the \":\".", n + 1)),
        }
    }
    (rules, errors)
}

/// The rules as text for the rules window (lines joined with "\n").
pub fn rules_to_text(rules: &[TagRule]) -> String {
    rules.iter().map(|r| format!("{}: {}", r.tags.join(", "), r.words.join(", "))).collect::<Vec<_>>().join("\n")
}

/// Lowercase, every run of non-letters/digits as one space, with a space at both ends, so that a
/// whole word can be found as " word ".
fn norm(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push(' ');
    for c in s.chars().flat_map(|c| c.to_lowercase()) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    if !out.ends_with(' ') {
        out.push(' ');
    }
    out
}

/// "DQ9Recompiled" -> "DQ 9 Recompiled", "PCPort" -> "PC Port": repository names often run words
/// together.
fn camel_split(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    for (i, &c) in cs.iter().enumerate() {
        if i > 0 {
            let p = cs[i - 1];
            let next_lower = cs.get(i + 1).is_some_and(|n| n.is_lowercase());
            let brk = (p.is_lowercase() && c.is_uppercase())
                || (p.is_alphabetic() && c.is_ascii_digit())
                || (p.is_ascii_digit() && c.is_alphabetic())
                || (p.is_uppercase() && c.is_uppercase() && next_lower);
            if brk {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

/// The text rules are matched against: name, repository, description and topics.
pub fn rule_text(p: &Project) -> String {
    let plain = format!("{} {} {} {} {}", p.title, p.repo, p.custom_name.as_deref().unwrap_or(""), p.description, p.topics.join(" "));
    let split = format!("{} {}", camel_split(&p.repo), camel_split(&p.title));
    format!("{}{}", norm(&plain), norm(&split))
}

/// Does `word` (as stored by `clean_word`) occur in `text` (from `rule_text`)?
fn word_matches(text: &str, word: &str) -> bool {
    match word.strip_suffix('*') {
        Some(stem) => {
            let stem = norm(stem);
            let stem = stem.trim_end(); // " recomp": the start of a word
            !stem.trim().is_empty() && text.contains(stem)
        }
        None => {
            let w = norm(word);
            !w.trim().is_empty() && text.contains(&w)
        }
    }
}

pub fn rule_matches(rule: &TagRule, text: &str) -> bool {
    rule.words.iter().any(|w| word_matches(text, w))
}

/// The tags the rules would give `p` that it does not have yet (any case), A-Z.
pub fn rule_tags_for(p: &Project, rules: &[TagRule]) -> Vec<String> {
    if rules.is_empty() {
        return Vec::new();
    }
    let text = rule_text(p);
    let have: std::collections::HashSet<String> = p.tags.iter().map(|t| t.to_lowercase()).collect();
    let new = rules.iter().filter(|r| rule_matches(r, &text)).flat_map(|r| r.tags.iter()).filter(|t| !have.contains(&t.to_lowercase()));
    clean_tags(new.map(|t| t.as_str()))
}

/// Give `p` the tags of every matching rule (it keeps its own; at most MAX_TAGS in all). Returns
/// whether its tags changed.
pub fn apply_rules(p: &mut Project, rules: &[TagRule]) -> bool {
    let new = rule_tags_for(p, rules);
    if new.is_empty() {
        return false;
    }
    let merged = clean_tags(p.tags.iter().chain(new.iter()).map(|t| t.as_str()));
    let changed = merged != p.tags;
    p.tags = merged;
    changed
}

/// What applying the rules to every project would add: (project index, new tags), only for
/// projects that would change.
pub fn plan_rules(projects: &[Project], rules: &[TagRule]) -> Vec<(usize, Vec<String>)> {
    projects
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let mut q = p.clone();
            if apply_rules(&mut q, rules) {
                let have: std::collections::HashSet<String> = p.tags.iter().map(|t| t.to_lowercase()).collect();
                Some((i, q.tags.into_iter().filter(|t| !have.contains(&t.to_lowercase())).collect()))
            } else {
                None
            }
        })
        .collect()
}
