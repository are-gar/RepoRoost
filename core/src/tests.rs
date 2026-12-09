use super::*;
use std::cell::{Cell, RefCell};
use std::sync::atomic::AtomicBool;

#[test]
fn parse_repo_cases() {
    let ok = |s: &str| parse_repo(s).map(|(a, b)| format!("{}/{}", a, b));
    assert_eq!(ok("https://github.com/owner/repo"), Some("owner/repo".into()));
    assert_eq!(ok("http://www.github.com/owner/repo/releases/tag/v1"), Some("owner/repo".into()));
    assert_eq!(ok("github.com/o/r.git"), Some("o/r".into()));
    assert_eq!(ok("  owner/repo  "), Some("owner/repo".into()));
    assert_eq!(ok("owner/repo.git"), Some("owner/repo".into()));
    assert_eq!(ok("owner"), None);
    assert_eq!(ok("owner/repo/extra"), None);
    assert_eq!(ok("https://example.com/a/b"), None);
    assert_eq!(ok(""), None);
    assert_eq!(ok("/repo"), None);
}

#[test]
fn url_quote_roundtrip() {
    assert_eq!(url_quote("v1.0/β"), "v1.0%2F%CE%B2");
    assert_eq!(url_unquote("v1.0%2F%CE%B2"), "v1.0/β");
    assert_eq!(url_unquote("100%"), "100%");
    assert_eq!(url_unquote("a%2"), "a%2");
}

const FEED: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:lang="en-US">
  <id>tag:github.com,2008:https://github.com/o/r/releases</id>
  <title>Release notes from r</title>
  <entry>
    <id>tag:github.com,2008:Repository/123/v1.2.3%2Fx</id>
    <updated>2026-11-17T10:20:30Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/o/r/releases/tag/v1.2.3%2Fx"/>
    <title>Release &amp; more</title>
    <author><name>someone</name></author>
  </entry>
  <entry><id>tag:github.com,2008:Repository/123/old</id><title>old</title></entry>
</feed>"#;

#[test]
fn feed_parse() {
    let r = parse_feed(FEED, "o", "r").unwrap().unwrap();
    assert_eq!(r.tag, "v1.2.3/x");
    assert_eq!(r.name, "Release & more");
    assert_eq!(r.published_at, "2026-11-17T10:20:30Z");
    assert_eq!(r.url, "https://github.com/o/r/releases/tag/v1.2.3%2Fx");
    assert_eq!(r.id, Id::Str("tag:github.com,2008:Repository/123/v1.2.3%2Fx".into()));
    assert_eq!(r.source, "feed");
    assert!(!r.prerelease);
}

#[test]
fn feed_edge_cases() {
    assert_eq!(parse_feed("<html>nope</html>", "o", "r"), Err(GitHubError::Other("Release feed was not valid XML.".into())));
    assert_eq!(parse_feed("<feed></feed>", "o", "r"), Ok(None));
    // no link: tag comes from the id, url falls back to the releases page
    let r = parse_feed("<feed><entry><id>tag:github.com,2008:Repository/9/v2</id><title>t</title></entry></feed>", "o", "r").unwrap().unwrap();
    assert_eq!(r.tag, "v2");
    assert_eq!(r.url, "https://github.com/o/r/releases");
    // a <feedback> or <entryx> element must not be mistaken for feed/entry
    assert_eq!(parse_feed("<feedback/>", "o", "r").is_err(), true);
    // single-quoted attributes and a non-alternate link first
    let x = "<feed><entry><id>i</id><link rel='self' href='https://github.com/self'/><link href='https://github.com/o/r/releases/tag/t'/></entry></feed>";
    let r = parse_feed(x, "o", "r").unwrap().unwrap();
    assert_eq!(r.url, "https://github.com/o/r/releases/tag/t");
    assert_eq!(r.tag, "t");
}

struct MockNet {
    feed: Result<String, GitHubError>,
    api: RefCell<Vec<(String, Result<Value, GitHubError>)>>,
    calls: RefCell<Vec<String>>,
    rate: Cell<Option<i64>>,
    urls: RefCell<Vec<(String, Result<Value, GitHubError>)>>,
    /// Status answered to PUT / DELETE (api_send).
    send_status: Cell<u32>,
}

impl MockNet {
    fn new(feed: Result<String, GitHubError>) -> Self {
        MockNet { feed, api: RefCell::new(vec![]), calls: RefCell::new(vec![]), rate: Cell::new(None), urls: RefCell::new(vec![]), send_status: Cell::new(204) }
    }
    fn on(self, prefix: &str, r: Result<Value, GitHubError>) -> Self {
        self.api.borrow_mut().push((prefix.to_string(), r));
        self
    }
    /// Answer for a full URL (other hosts), matched by prefix.
    fn url(self, prefix: &str, r: Result<Value, GitHubError>) -> Self {
        self.urls.borrow_mut().push((prefix.to_string(), r));
        self
    }
}

impl Net for MockNet {
    fn api_send(&self, method: &str, path: &str, _t: &str) -> Result<u32, GitHubError> {
        self.calls.borrow_mut().push(format!("{} {}", method, path));
        Ok(self.send_status.get())
    }
    fn api_get(&self, path: &str, _t: &str) -> Result<Value, GitHubError> {
        self.calls.borrow_mut().push(path.to_string());
        for (p, r) in self.api.borrow().iter() {
            if path.starts_with(p.as_str()) {
                return r.clone();
            }
        }
        Err(GitHubError::not_found())
    }
    fn feed_get(&self, _o: &str, _r: &str) -> Result<String, GitHubError> {
        self.calls.borrow_mut().push("feed".into());
        self.feed.clone()
    }
    fn http_json(&self, url: &str) -> Result<Value, GitHubError> {
        self.calls.borrow_mut().push(url.to_string());
        for (p, r) in self.urls.borrow().iter() {
            if url.to_lowercase().starts_with(&p.to_lowercase()) { // real servers match names case-insensitively
                return r.clone();
            }
        }
        Err(GitHubError::not_found())
    }
    fn rate_remaining(&self) -> Option<i64> {
        self.rate.get()
    }
}

#[test]
fn get_latest_prefers_feed() {
    let net = MockNet::new(Ok(FEED.into()));
    let r = get_latest(&net, "o", "r", "", true).unwrap().unwrap();
    assert_eq!(r.source, "feed");
    assert_eq!(net.calls.borrow().as_slice(), ["feed"]);
}

#[test]
fn get_latest_falls_back_to_api_then_tags() {
    // feed 404 -> releases list (draft skipped)
    let rel = json!([{"id": 1, "draft": true, "tag_name": "d"}, {"id": 7, "tag_name": "v9", "name": "Nine", "published_at": "2026-01-02T00:00:00Z", "html_url": "https://github.com/o/r/releases/tag/v9", "prerelease": true}]);
    let net = MockNet::new(Err(GitHubError::not_found())).on("/repos/o/r/releases?", Ok(rel));
    let r = get_latest(&net, "o", "r", "", true).unwrap().unwrap();
    assert_eq!((r.id.clone(), r.tag.as_str(), r.prerelease, r.source.as_str()), (Id::Int(7), "v9", true, "release"));
    // nothing but tags
    let net = MockNet::new(Ok("<feed></feed>".into())).on("/repos/o/r/releases?", Ok(json!([]))).on("/repos/o/r/tags", Ok(json!([{"name": "v0/1", "commit": {"sha": "abc"}}])));
    let r = get_latest(&net, "o", "r", "", true).unwrap().unwrap();
    assert_eq!((r.source.as_str(), r.id.clone(), r.url.as_str()), ("tag", Id::Str("abc".into()), "https://github.com/o/r/releases/tag/v0%2F1"));
    // an existing repository without releases or tags: the API answers 200 with empty lists
    let net = MockNet::new(Ok("<feed></feed>".into())).on("/repos/o/r/releases?", Ok(json!([]))).on("/repos/o/r/tags", Ok(json!([])));
    assert_eq!(get_latest(&net, "o", "r", "", true), Ok(None));
    // a missing repository: every endpoint answers 404 -> an error, not "no releases"
    let net = MockNet::new(Ok("<feed></feed>".into()));
    assert_eq!(get_latest(&net, "o", "r", "", true), Err(GitHubError::not_found_check()));
}

#[test]
fn stable_only_uses_api_latest_then_falls_through() {
    let net = MockNet::new(Ok(FEED.into())).on("/repos/o/r/releases/latest", Ok(json!({"id": 5, "tag_name": "v5", "html_url": "https://github.com/o/r/releases/tag/v5"})));
    let r = get_latest(&net, "o", "r", "", false).unwrap().unwrap();
    assert_eq!(r.tag, "v5");
    assert!(!net.calls.borrow().contains(&"feed".to_string()));
    // rate limit is passed on, not swallowed
    let net = MockNet::new(Ok(FEED.into())).on("/repos/o/r/releases/latest", Err(GitHubError::RateLimit("limit".into())));
    assert_eq!(get_latest(&net, "o", "r", "", false), Err(GitHubError::RateLimit("limit".into())));
}

fn proj(owner: &str, repo: &str) -> Project {
    normalize_project(&json!({"owner": owner, "repo": repo})).unwrap()
}

fn rel(id: i64, tag: &str, date: &str) -> Release {
    Release { id: Id::Int(id), tag: tag.into(), name: String::new(), published_at: date.into(), url: String::new(), prerelease: false, source: "release".into() }
}

#[test]
fn update_detection_and_apply_result() {
    let mut p = proj("o", "r");
    p.fmt = Some(2);
    p.latest = Some(rel(1, "v1", "2026-01-01"));
    p.seen_id = Some(Id::Int(1));
    p.seen_tag = Some("v1".into());
    assert!(!has_update(&p));
    assert_eq!(status_text(&p), "Up to date");
    apply_result(&mut p, Some(rel(2, "v2", "2026-02-01")), None, "2026-11-19T10:00:00");
    assert!(has_update(&p));
    assert_eq!(status_text(&p), "Update available: v1 -> v2");
    // same tag, different id scheme (API id vs feed id): acknowledgement is carried over, no false update
    p.seen_id = Some(Id::Int(2));
    p.seen_tag = Some("v2".into());
    apply_result(&mut p, Some(Release { id: Id::Str("feed:2".into()), ..rel(0, "v2", "x") }), None, "n");
    assert!(!has_update(&p));
    // an error keeps the old data
    apply_result(&mut p, None, Some("Network error".into()), "n2");
    assert_eq!(status_text(&p), "Error: Network error");
    assert!(p.latest.is_some());
    // old-format entry that found nothing before: baseline instead of a false update
    let mut q = proj("o", "q");
    apply_result(&mut q, Some(rel(9, "v9", "")), None, "n");
    assert!(!has_update(&q));
    assert_eq!(q.fmt, Some(2));
    // no releases
    let z = proj("o", "z");
    assert_eq!(status_text(&z), "No releases published");
}

#[test]
fn normalize_rejects_and_cleans_input() {
    assert!(normalize_project(&json!({"owner": "a b", "repo": "r"})).is_none());
    assert!(normalize_project(&json!({"owner": "a", "repo": "../x"})).is_none());
    assert!(normalize_project(&json!(42)).is_none());
    let p = normalize_project(&json!({
        "owner": "o", "repo": "r", "html_url": "javascript:alert(1)", "custom_name": "  My   name \n here ",
        "latest": {"id": true, "tag": "v1", "url": "file:///etc/passwd", "source": "weird"}, "seen_id": 3.5, "fmt": 7
    })).unwrap();
    assert_eq!(p.html_url, "https://github.com/o/r");
    assert_eq!(p.custom_name.as_deref(), Some("My name here"));
    assert_eq!(display_name(&p), "My name here");
    let l = p.latest.unwrap();
    assert_eq!((l.id, l.url.as_str(), l.source.as_str()), (Id::Str("v1".into()), "https://github.com/o/r/releases", "release"));
    assert_eq!((p.seen_id, p.fmt), (None, None));
    // plain strings
    assert_eq!(normalize_project(&json!("https://github.com/a/b")).unwrap().repo, "b");
    // long custom name is cut
    let long = "x".repeat(200);
    assert_eq!(clean_name(&long).chars().count(), MAX_CUSTOM_NAME);
}

#[test]
fn import_merge_export() {
    let raw = json!({"projects": [{"owner": "A", "repo": "one"}, "a/ONE", {"owner": "bad name", "repo": "x"}, "b/two", 5]});
    let (list, skipped) = parse_import(&raw).unwrap();
    assert_eq!((list.len(), skipped), (2, 3));
    assert!(parse_import(&json!({"projects": "x"})).is_none());
    assert!(parse_import(&json!("x")).is_none());
    assert_eq!(parse_import(&json!(["x/y", "z/w"])).unwrap().0.len(), 2);
    // the cap
    let many: Vec<Value> = (0..MAX_PROJECTS + 100).map(|i| json!(format!("o/r{}", i))).collect();
    let (l, s) = parse_import(&Value::Array(many)).unwrap();
    assert_eq!((l.len(), s), (MAX_PROJECTS, 100));
    // merge never overwrites an existing repo (so custom names of new files are not applied to existing entries)
    let mut mine = vec![proj("a", "one")];
    let mut theirs = proj("A", "One");
    theirs.custom_name = Some("Renamed".into());
    assert_eq!(merge_projects(&mut mine, vec![theirs, proj("c", "three")]), 1);
    assert_eq!(mine.len(), 2);
    assert_eq!(mine[0].custom_name, None);
    // export has no token
    let e = build_export(&mine, &Settings::default(), "2026-11-19T10:00:00").to_string();
    assert!(!e.contains("token") && e.contains("\"format\":2"));
}

#[test]
fn json_file_is_compatible_with_the_python_version() {
    let mut p = proj("o", "r");
    p.latest = Some(Release { url: "https://github.com/o/r/releases/tag/v1".into(), ..rel(5, "v1", "2026-01-01T00:00:00Z") });
    p.seen_id = Some(Id::Int(5));
    let d = Data { settings: Settings { theme: "dark".into(), ..Settings::default() }, projects: vec![p.clone()], ..Data::default() };
    let text = data_to_json(&d);
    // key order and shape as written by the Python version
    let keys: Vec<&str> = ["\"owner\"", "\"repo\"", "\"title\"", "\"description\"", "\"html_url\"", "\"include_prereleases\"", "\"fmt\"", "\"latest\"", "\"seen_id\"", "\"seen_tag\"", "\"last_checked\"", "\"error\""].to_vec();
    let pos: Vec<usize> = keys.iter().map(|k| text.find(k).unwrap()).collect();
    assert!(pos.windows(2).all(|w| w[0] < w[1]), "{}", text);
    assert!(!text.contains("custom_name"));
    assert!(text.contains("\"fmt\": null") && text.contains("\"id\": 5") && text.contains("\"sort_asc\": true"));
    let back = parse_data(&text).unwrap();
    assert_eq!(back.projects, d.projects);
    assert_eq!(back.settings.theme, "dark");
    // a file as written by the Python app (BOM, ids as ints and strings, fmt 2)
    let py = "\u{feff}{\"settings\": {\"token\": \"t\", \"check_on_launch\": true, \"theme\": \"light\", \"sort_col\": \"published\", \"sort_asc\": false}, \"projects\": [{\"owner\": \"x\", \"repo\": \"y\", \"title\": \"Y\", \"description\": \"d\", \"html_url\": \"https://github.com/x/y\", \"include_prereleases\": true, \"fmt\": 2, \"latest\": {\"id\": \"tag:github.com,2008:Repository/1/v1\", \"tag\": \"v1\", \"name\": \"n\", \"published_at\": \"2026-11-17T00:00:00Z\", \"url\": \"https://github.com/x/y/releases/tag/v1\", \"prerelease\": false, \"source\": \"feed\"}, \"seen_id\": \"tag:github.com,2008:Repository/1/v1\", \"seen_tag\": \"v1\", \"last_checked\": \"2026-11-18T14:45:00\", \"error\": null}]}";
    let d = parse_data(py).unwrap();
    assert_eq!((d.settings.token.as_str(), d.settings.check_on_launch, d.settings.sort_col.as_str(), d.settings.sort_asc), ("t", true, "published", false));
    assert_eq!(d.projects.len(), 1);
    assert!(!has_update(&d.projects[0]));
    // broken files are rejected so the caller can keep a .bak
    assert!(parse_data("{not json").is_none());
    assert!(parse_data("[1,2]").is_none());
    assert!(parse_data("{\"projects\": 5}").is_none());
}

#[test]
fn sorting_rules() {
    let mut a = proj("o", "alpha");
    let mut b = proj("o", "Bravo");
    let mut c = proj("o", "charlie");
    let d = proj("o", "delta"); // no releases
    a.latest = Some(rel(1, "v1", "2026-03-01"));
    a.seen_id = Some(Id::Int(1));
    b.latest = Some(rel(2, "v2", "2026-05-01")); // update (seen_id None)
    c.latest = Some(rel(3, "v3", "2026-04-01"));
    c.seen_id = Some(Id::Int(3));
    c.error = Some("boom".into());
    let v = vec![a, b, c, d];
    let names = |o: Vec<usize>| o.into_iter().map(|i| v[i].repo.clone()).collect::<Vec<_>>();
    assert_eq!(names(sort_order(&v, "name", true)), ["alpha", "Bravo", "charlie", "delta"]);
    assert_eq!(names(sort_order(&v, "name", false)), ["delta", "charlie", "Bravo", "alpha"]);
    assert_eq!(names(sort_order(&v, "published", false)), ["Bravo", "charlie", "alpha", "delta"]); // undated last
    assert_eq!(names(sort_order(&v, "published", true)), ["alpha", "charlie", "Bravo", "delta"]);
    assert_eq!(names(sort_order(&v, "status", true)), ["Bravo", "charlie", "delta", "alpha"]); // update, error, none, up to date
    assert_eq!(names(sort_order(&v, "status", false)), ["alpha", "delta", "charlie", "Bravo"]);
    assert_eq!(names(sort_order(&v, "", true))[0], "Bravo"); // default: updates first
}

#[test]
fn labels() {
    let mut p = proj("o", "r");
    assert_eq!((release_label(&p).as_str(), published_label(&p).as_str(), checked_label(&p).as_str()), ("-", "-", "never"));
    p.last_checked = "2026-11-18T14:45:09".into();
    assert_eq!(checked_label(&p), "2026-11-18 14:45");
    let mut r = rel(1, "v1", "2026-11-17T01:02:03Z");
    r.prerelease = true;
    p.latest = Some(r.clone());
    assert_eq!((release_label(&p).as_str(), published_label(&p).as_str()), ("v1 (pre-release)", "2026-11-17"));
    r.source = "tag".into();
    p.latest = Some(r);
    assert_eq!(release_label(&p), "v1 (tag)");
}

#[test]
fn column_layout_fills_the_width() {
    for avail in [700, 1000, 1066, 1200, 1400, 1900] {
        let w = layout_columns(&COL_BASE, &COL_MIN, avail);
        assert_eq!(w.len(), COL_BASE.len());
        assert!(w.iter().zip(COL_MIN).all(|(&a, m)| a >= m), "{:?}", w);
        if avail >= COL_MIN.iter().sum::<i32>() {
            assert_eq!(w.iter().sum::<i32>(), avail, "avail {} -> {:?}", avail, w);
        }
    }
    let w = layout_columns(&COL_BASE, &COL_MIN, COL_BASE.iter().sum()); // preferred total
    assert_eq!(w, COL_BASE.to_vec());
}

#[test]
fn rename_rules() {
    let mut p = proj("o", "repo");
    assert_eq!(apply_rename(&mut p, "  My  App "), Some("Renamed to My App.".into()));
    assert_eq!(apply_rename(&mut p, "My App"), None);
    assert_eq!(apply_rename(&mut p, "repo"), Some("Name reset to repo.".into()));
    assert_eq!(p.custom_name, None);
    assert_eq!(apply_rename(&mut p, ""), None);
}

#[test]
fn clean_user_cases() {
    assert_eq!(clean_user(" octocat "), Some("octocat".into()));
    assert_eq!(clean_user("@octo-cat"), Some("octo-cat".into()));
    assert_eq!(clean_user("https://github.com/octocat/"), Some("octocat".into()));
    assert_eq!(clean_user(""), None);
    assert_eq!(clean_user("-bad"), None);
    assert_eq!(clean_user("a/b"), None);
    assert_eq!(clean_user(&"x".repeat(40)), None);
}

fn star(full: &str) -> Value {
    let name = full.split('/').nth(1).unwrap();
    json!({"full_name": full, "name": name, "description": "d", "html_url": format!("https://github.com/{}", full)})
}

#[test]
fn fetch_starred_pages_and_errors() {
    let page1: Vec<Value> = (0..100).map(|i| star(&format!("o/r{}", i))).collect();
    let net = MockNet::new(Err(GitHubError::not_found()))
        .on("/users/me/starred?per_page=100&page=1", Ok(Value::Array(page1)))
        .on("/users/me/starred?per_page=100&page=2", Ok(json!([star("x/last"), {"full_name": "bad name/!"}])));
    let r = fetch_starred(&net, "me", "").unwrap();
    assert_eq!(r.len(), 101);
    assert_eq!((r[100].owner.as_str(), r[100].repo.as_str()), ("x", "last"));
    assert_eq!(net.calls.borrow().len(), 2);
    // blank user = the token's owner
    let net = MockNet::new(Err(GitHubError::not_found())).on("/user/starred", Ok(json!([star("a/b")])));
    assert_eq!(fetch_starred(&net, "", "t").unwrap().len(), 1);
    // unknown user
    let net = MockNet::new(Err(GitHubError::not_found()));
    assert!(matches!(fetch_starred(&net, "nobody", ""), Err(GitHubError::NotFound(m)) if m.contains("nobody")));
}

#[test]
fn star_sync_plan() {
    let info = |o: &str, r: &str| RepoInfo { owner: o.into(), repo: r.into(), title: r.into(), description: String::new(), html_url: String::new(), host: None, kind: None, topics: Vec::new() };
    let mut manual = proj("keep", "manual"); // added by hand, not starred any more: never removed
    manual.starred = false;
    let mut gone = proj("old", "star");
    gone.starred = true;
    let mut still = proj("Still", "Starred");
    still.starred = true;
    let existing = vec![manual, gone, still];
    let plan = plan_star_sync(&existing, &[info("still", "starred"), info("new", "one"), info("NEW", "ONE")]);
    assert_eq!(plan.present, 2); // "still/starred" and the duplicate "NEW/ONE"
    assert_eq!(plan.unstarred, vec!["old/star".to_string()]);
    assert_eq!(plan.new.len(), 1);
    let p = &plan.new[0];
    assert!(p.starred && p.seen_id.is_none() && p.fmt.is_none());
    assert_eq!(p.html_url, "https://github.com/new/one"); // empty url falls back
    // the flag survives a save/load round trip, and is not written for normal projects
    let d = Data { settings: Settings::default(), projects: vec![p.clone(), proj("a", "b")], ..Data::default() };
    let text = data_to_json(&d);
    assert_eq!(text.matches("\"starred\"").count(), 1);
    assert!(!text.contains("github_user"));
    assert_eq!(parse_data(&text).unwrap().projects[0].starred, true);
    // the cap
    let full: Vec<Project> = (0..MAX_PROJECTS - 1).map(|i| proj("o", &format!("r{}", i))).collect();
    let plan = plan_star_sync(&full, &[info("a", "1"), info("a", "2"), info("a", "3")]);
    assert_eq!((plan.new.len(), plan.over_cap), (1, 2));
}

#[test]
fn github_user_setting_roundtrip() {
    let d = Data { settings: Settings { github_user: "octocat".into(), ..Settings::default() }, projects: vec![], ..Data::default() };
    assert_eq!(parse_data(&data_to_json(&d)).unwrap().settings.github_user, "octocat");
    assert_eq!(parse_data(r#"{"settings": {"github_user": "bad/name"}}"#).unwrap().settings.github_user, "");
}

#[test]
fn last_sync_setting_roundtrip_and_label() {
    let d = Data { settings: Settings { last_sync: "2026-11-25T15:05:09".into(), ..Settings::default() }, projects: vec![], ..Data::default() };
    assert_eq!(parse_data(&data_to_json(&d)).unwrap().settings.last_sync, "2026-11-25T15:05:09");
    assert_eq!(last_sync_label("2026-11-25T15:05:09"), "Last sync: Nov 25, 2026, 3:05 PM");
    assert_eq!(last_sync_label("2026-01-04T09:30:00"), "Last sync: Jan 4, 2026, 9:30 AM");
    assert_eq!(last_sync_label("2026-06-01T00:07:00"), "Last sync: Jun 1, 2026, 12:07 AM");
    assert_eq!(last_sync_label("2026-06-01T12:00:00"), "Last sync: Jun 1, 2026, 12:00 PM");
    assert_eq!(last_sync_label(""), "Last sync: never");
    assert_eq!(last_sync_label("garbage"), "Last sync: never");
}

#[test]
fn launch_refresh_defaults_on() {
    assert!(Settings::default().check_on_launch);
    assert!(parse_data(r#"{"settings": {}}"#).unwrap().settings.check_on_launch);
    assert!(!parse_data(r#"{"settings": {"check_on_launch": false}}"#).unwrap().settings.check_on_launch);
}


// ----- other hosts: GitLab, Gitea / Forgejo, self-hosted -----
fn segs(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

#[test]
fn parse_project_ref_cases() {
    let pr = |t: &str| parse_project_ref(t).map(|r| (r.host, r.kind, r.segs));
    let t = |h: &str, k: Option<&str>, v: &[&str]| Some((h.to_string(), k.map(String::from), segs(v)));
    assert_eq!(pr("owner/repo"), t("", None, &["owner", "repo"]));
    assert_eq!(pr("https://github.com/o/r/releases"), t("", None, &["o", "r"]));
    assert_eq!(pr("https://codeberg.org/forgejo/forgejo/releases/tag/v1"), t("codeberg.org", Some("gitea"), &["forgejo", "forgejo"]));
    assert_eq!(pr("codeberg.org/o/r.git"), t("codeberg.org", Some("gitea"), &["o", "r"]));
    assert_eq!(pr("https://gitlab.com/gitlab-org/cli/-/releases"), t("gitlab.com", Some("gitlab"), &["gitlab-org", "cli"]));
    assert_eq!(pr("https://gitlab.com/a/b/c/-/tags"), t("gitlab.com", Some("gitlab"), &["a", "b", "c"]));
    assert_eq!(pr("https://git.example.org/o/r"), t("git.example.org", None, &["o", "r"]));
    assert_eq!(pr("http://10.0.0.5:3000/o/r"), t("http://10.0.0.5:3000", None, &["o", "r"]));
    assert_eq!(pr("HTTPS://Codeberg.ORG/O/R?tab=x#y"), t("codeberg.org", Some("gitea"), &["O", "R"]));
    assert_eq!(pr("https://user:pw@codeberg.org/o/r"), None);
    assert_eq!(pr("https://codeberg.org/onlyowner"), None);
    assert_eq!(pr("https://github.com/onlyowner"), None);
    assert_eq!(pr("https://codeberg.org/o/../x"), None);
    assert_eq!(pr("hello"), None);
    assert_eq!(pr(""), None);
    assert_eq!(pr("bad host.org/o/r"), None);
}

#[test]
fn keys_labels_and_pages() {
    let gh = proj("O", "R");
    assert_eq!((project_key(&gh).as_str(), repo_label(&gh).as_str()), ("o/r", "O/R"));
    let cb = normalize_project(&json!({"owner": "O", "repo": "R", "host": "Codeberg.org", "kind": "gitea"})).unwrap();
    assert_eq!((project_key(&cb).as_str(), repo_label(&cb).as_str()), ("codeberg.org/o/r", "codeberg.org/O/R"));
    assert_eq!(release_page(&cb), "https://codeberg.org/O/R/releases");
    let gl = normalize_project(&json!({"owner": "g/s", "repo": "p", "host": "gitlab.com", "kind": "gitlab"})).unwrap();
    assert_eq!(release_page(&gl), "https://gitlab.com/g/s/p/-/releases");
    assert_eq!(repo_page(&gl), "https://gitlab.com/g/s/p");
    let lan = normalize_project(&json!({"owner": "o", "repo": "r", "host": "http://10.0.0.5:3000", "kind": "gitea"})).unwrap();
    assert_eq!((project_key(&lan).as_str(), project_base(&lan).as_str()), ("10.0.0.5:3000/o/r", "http://10.0.0.5:3000"));
}

fn gitea_net() -> MockNet {
    MockNet::new(Err(GitHubError::not_found()))
        .url("http://h:1/api/v1/repos/own/proj/releases", Ok(json!([
            {"id": 90, "tag_name": "v3.0.0-rc1", "name": "RC", "draft": false, "prerelease": true, "published_at": "2026-11-20T10:00:00Z", "html_url": "http://h:1/own/proj/releases/tag/v3.0.0-rc1"},
            {"id": 80, "tag_name": "v2.9.0", "name": "Stable", "draft": false, "prerelease": false, "published_at": "2026-11-10T10:00:00Z", "html_url": "http://evil.example/x"},
            {"id": 99, "tag_name": "v9-draft", "draft": true, "published_at": "2026-11-21T10:00:00Z"}
        ])))
        .url("http://h:1/api/v1/repos/own/proj", Ok(json!({"full_name": "Own/Proj", "name": "Proj", "description": "d", "html_url": "http://h:1/Own/Proj"})))
        .url("http://h:1/api/v1/repos/own/tagsonly/releases", Ok(json!([])))
        .url("http://h:1/api/v1/repos/own/tagsonly", Ok(json!({"full_name": "own/tagsonly", "name": "tagsonly"})))
        .url("http://h:1/api/v4/projects/grp%2Fsub%2Fapp/releases", Ok(json!([
            {"tag_name": "v9.9.9", "released_at": "2099-01-01T00:00:00Z", "upcoming_release": true, "_links": {"self": "http://evil.example/x"}},
            {"tag_name": "v1.4.0", "name": "One four", "released_at": "2026-11-15T08:00:00Z", "upcoming_release": false, "_links": {"self": "http://h:1/grp/sub/app/-/releases/v1.4.0"}}
        ])))
        .url("http://h:1/api/v4/projects/grp%2Fsub%2Fapp", Ok(json!({"path_with_namespace": "grp/sub/app", "name": "App", "description": "gl", "web_url": "http://h:1/grp/sub/app"})))
        .url("http://h:1/api/v4/projects/grp%2Fpriv", Err(GitHubError::Other("The server asks for a sign-in (HTTP 401).".into())))
}

#[test]
fn resolve_gitea_forgejo_detected_on_unknown_host() {
    let net = gitea_net();
    let (info, l) = resolve_project(&net, "http://h:1", None, &segs(&["own", "proj"]), true).unwrap();
    assert_eq!((info.owner.as_str(), info.repo.as_str(), info.kind.as_deref(), info.host.as_deref()), ("Own", "Proj", Some("gitea"), Some("http://h:1")));
    assert_eq!((l.tag.as_str(), l.prerelease, l.id.clone()), ("v3.0.0-rc1", true, Id::Int(90)));
    let (_, stable) = resolve_project(&net, "http://h:1", None, &segs(&["own", "proj"]), false).unwrap();
    assert_eq!(stable.tag, "v2.9.0");
    assert_eq!(stable.url, "http://h:1/Own/Proj/releases/tag/v2.9.0"); // foreign link replaced by the host's own page
}

#[test]
fn resolve_gitlab_with_subgroup() {
    let net = gitea_net();
    let (info, l) = resolve_project(&net, "http://h:1", None, &segs(&["grp", "sub", "app"]), true).unwrap();
    assert_eq!((info.owner.as_str(), info.repo.as_str(), info.kind.as_deref()), ("grp/sub", "app", Some("gitlab")));
    assert_eq!((l.tag.as_str(), l.id.clone(), l.url.as_str()), ("v1.4.0", Id::Str("v1.4.0".into()), "http://h:1/grp/sub/app/-/releases/v1.4.0"));
}

#[test]
fn resolve_rejects_tags_only_missing_private_unreachable() {
    let net = gitea_net();
    assert!(matches!(resolve_project(&net, "http://h:1", Some("gitea"), &segs(&["own", "tagsonly"]), true), Err(GitHubError::NoReleases(m)) if m.contains("no official releases")));
    assert!(matches!(resolve_project(&net, "http://h:1", None, &segs(&["nope", "missing"]), true), Err(GitHubError::NotFound(m)) if m.contains("Could not find")));
    assert!(matches!(resolve_project(&net, "http://h:1", Some("gitlab"), &segs(&["grp", "priv"]), true), Err(GitHubError::Other(m)) if m.contains("sign-in")));
    let down = MockNet::new(Err(GitHubError::not_found())).url("http://h:1/", Err(GitHubError::Network("down".into())));
    assert!(matches!(resolve_project(&down, "http://h:1", None, &segs(&["a", "b"]), true), Err(GitHubError::Network(_))));
    assert_eq!(down.calls.borrow().len(), 1, "an unreachable server is probed once, not once per kind");
}

#[test]
fn check_path_uses_no_token_and_handles_lost_releases() {
    let net = gitea_net();
    let l = fetch_latest_for(&net, "http://h:1", Some("gitea"), "Own", "Proj", "SECRET", true).unwrap().unwrap();
    assert_eq!(l.tag, "v3.0.0-rc1");
    assert!(net.calls.borrow().iter().all(|c| !c.contains("SECRET")));
    assert_eq!(fetch_latest_for(&net, "http://h:1", Some("gitea"), "own", "tagsonly", "", true), Ok(None));
}

#[test]
fn other_host_projects_storage_and_compat() {
    let gh = proj("o", "r");
    let gj = serde_json::to_string(&gh).unwrap();
    assert!(!gj.contains("\"host\"") && !gj.contains("\"kind\""), "GitHub projects must serialize exactly as before");
    assert!(gj.starts_with("{\"owner\":\"o\",\"repo\":\"r\",\"title\":"), "{}", gj);
    let n = normalize_project(&json!({"owner": "grp/sub", "repo": "app", "host": "GitLab.com", "kind": "gitlab", "html_url": "https://evil.example/x",
        "latest": {"id": "v1", "tag": "v1", "url": "https://evil.example/y", "published_at": "2026-01-01"}, "fmt": 2})).unwrap();
    assert_eq!((n.host.as_deref(), n.html_url.as_str()), (Some("gitlab.com"), "https://gitlab.com/grp/sub/app"));
    assert_eq!(n.latest.as_ref().unwrap().url, "https://gitlab.com/grp/sub/app/-/releases");
    let nj = serde_json::to_string(&n).unwrap();
    assert!(nj.starts_with("{\"owner\":\"grp/sub\",\"repo\":\"app\",\"host\":\"gitlab.com\",\"kind\":\"gitlab\",\"title\":"), "{}", nj);
    assert!(normalize_project(&json!({"owner": "o", "repo": "r", "host": "github.com", "kind": "gitea"})).unwrap().host.is_none());
    for bad in [json!({"owner": "a/b", "repo": "r"}), json!({"owner": "o", "repo": "r", "host": "x.org"}), json!({"owner": "o", "repo": "r", "host": "x.org", "kind": "svn"}),
        json!({"owner": "o", "repo": "r", "host": "bad host", "kind": "gitea"}), json!({"owner": "o/../x", "repo": "r", "host": "x.org", "kind": "gitea"})] {
        assert!(normalize_project(&bad).is_none(), "{}", bad);
    }
    assert_eq!(normalize_project(&json!("https://codeberg.org/o/r")).unwrap().host.as_deref(), Some("codeberg.org"));
    assert!(normalize_project(&json!("https://git.example.org/o/r")).is_none());
    let raw = json!({"projects": [n.clone(), gh.clone(), "owner/x", "https://git.example.org/o/r", "garbage"]});
    let (imp, skipped) = parse_import(&raw).unwrap();
    assert_eq!((imp.len(), skipped), (3, 2));
    let (again, _) = parse_import(&build_export(&imp, &Settings::default(), "2026-11-22T00:00:00")).unwrap();
    assert_eq!(again.iter().map(project_key).collect::<Vec<_>>(), imp.iter().map(project_key).collect::<Vec<_>>());
}

#[cfg(test)]
mod filter_tests {
    use super::*;

    fn proj(owner: &str, repo: &str, custom: Option<&str>, release: Option<&str>, seen: Option<&str>, err: Option<&str>) -> Project {
        let mut p = super::proj(owner, repo);
        p.title = repo.to_string();
        p.custom_name = custom.map(|c| c.to_string());
        p.latest = release.map(|r| Release { id: Id::Str(r.to_string()), tag: r.to_string(), name: r.to_string(), published_at: String::new(), url: String::new(), prerelease: false, source: "release".into() });
        p.seen_id = seen.map(|s| Id::Str(s.to_string()));
        p.error = err.map(|e| e.to_string());
        p
    }

    fn sample() -> Vec<Project> {
        vec![
            proj("a", "emu-roms", None, Some("v1"), Some("v1"), None),
            proj("b", "tool", None, Some("v2"), Some("v1"), None),
            proj("c", "broken", None, None, None, Some("boom")),
            proj("d", "empty", None, None, None, None),
            proj("Zed", "Game-Launcher", Some("My Launcher"), Some("v3"), Some("v3"), None),
        ]
    }

    fn names(ps: &[Project], q: &str, k: &str) -> Vec<String> {
        let m = filter_matches(ps, q, k);
        ps.iter().zip(m).filter(|(_, ok)| *ok).map(|(p, _)| p.repo.clone()).collect()
    }

    #[test]
    fn status_kinds() {
        let ps = sample();
        let k: Vec<&str> = ps.iter().map(status_kind).collect();
        assert_eq!(k, ["ok", "update", "error", "none", "ok"]);
    }

    #[test]
    fn text_search_is_case_insensitive_and_needs_every_word() {
        let ps = sample();
        assert_eq!(names(&ps, "", "all").len(), 5);
        assert_eq!(names(&ps, "   ", "all").len(), 5);
        assert_eq!(names(&ps, "EMU", "all"), ["emu-roms"]);
        assert_eq!(names(&ps, "emu roms", "all"), ["emu-roms"]);
        assert_eq!(names(&ps, "roms emu", "all"), ["emu-roms"]);
        assert_eq!(names(&ps, "zed/game", "all"), ["Game-Launcher"]); // owner/repo address
        assert_eq!(names(&ps, "my launcher", "all"), ["Game-Launcher"]); // custom display name
        assert!(names(&ps, "nomatch", "all").is_empty());
        assert!(names(&ps, "emu nomatch", "all").is_empty());
    }

    #[test]
    fn status_filter_and_text_combine() {
        let ps = sample();
        assert_eq!(names(&ps, "", "update"), ["tool"]);
        assert_eq!(names(&ps, "", "error"), ["broken"]);
        assert_eq!(names(&ps, "", "none"), ["empty"]);
        assert_eq!(names(&ps, "", "ok"), ["emu-roms", "Game-Launcher"]);
        assert_eq!(names(&ps, "game", "ok"), ["Game-Launcher"]);
        assert!(names(&ps, "game", "error").is_empty());
        assert_eq!(status_filter_text("error"), "Errors");
        assert_eq!(status_filter_text("???"), "Any status");
    }

    #[test]
    fn limit_is_large_enough_for_hundreds_of_projects() {
        assert!(MAX_PROJECTS >= 2000);
        let items: Vec<serde_json::Value> = (0..1500).map(|i| serde_json::json!({"owner": "o", "repo": format!("r{}", i)})).collect();
        let text = serde_json::json!({"projects": items}).to_string();
        let d = parse_data(&text).unwrap();
        assert_eq!(d.projects.len(), 1500);
    }
}

#[cfg(test)]
mod source_tests {
    use super::*;

    fn mk(owner: &str, repo: &str, host: Option<&str>) -> Project {
        let mut p = super::proj(owner, repo);
        p.title = repo.to_string();
        p.host = host.map(|h| h.to_string());
        p.kind = host.map(|_| "gitea".to_string());
        p
    }

    fn sample() -> Vec<Project> {
        vec![
            mk("o", "zeta", None),
            mk("g", "alpha", Some("gitlab.com")),
            mk("f", "forgejo", Some("codeberg.org")),
            mk("t", "tool", Some("git.example.com")),
            mk("a", "aaa", None),
            mk("l", "local", Some("http://127.0.0.1:3000")),
            mk("h", "up", Some("GitLab.com")),
        ]
    }

    fn order(ps: &[Project], col: &str, asc: bool) -> Vec<String> {
        sort_order(ps, col, asc).into_iter().map(|i| ps[i].repo.clone()).collect()
    }

    #[test]
    fn source_labels() {
        let l: Vec<String> = sample().iter().map(source_label).collect();
        assert_eq!(l, ["GitHub", "GitLab", "Codeberg", "git.example.com", "GitHub", "127.0.0.1:3000", "GitLab"]);
        assert_eq!(repo_path(&sample()[1]), "g/alpha"); // no host in the Repository column
    }

    #[test]
    fn source_sort_groups_then_names() {
        let ps = sample();
        assert!(SORTABLE.contains(&"source"));
        assert_eq!(order(&ps, "source", true), ["aaa", "zeta", "alpha", "up", "forgejo", "local", "tool"]);
        // reversed: the groups flip, the names inside a group stay A-Z
        assert_eq!(order(&ps, "source", false), ["tool", "local", "forgejo", "alpha", "up", "aaa", "zeta"]);
        // the Repository column sorts by what it shows
        let by_repo: Vec<String> = sort_order(&ps, "repo", true).into_iter().map(|i| repo_path(&ps[i])).collect();
        let mut want: Vec<String> = ps.iter().map(repo_path).collect();
        want.sort_by_key(|s| s.to_lowercase());
        assert_eq!(by_repo, want);
    }

    #[test]
    fn search_matches_the_source() {
        let ps = sample();
        let names = |q: &str| -> Vec<String> {
            let m = filter_matches(&ps, q, "all");
            ps.iter().zip(m).filter(|(_, ok)| *ok).map(|(p, _)| p.repo.clone()).collect()
        };
        assert_eq!(names("gitlab"), ["alpha", "up"]);
        assert_eq!(names("codeberg"), ["forgejo"]);
        assert_eq!(names("github"), ["zeta", "aaa"]);
    }

    #[test]
    fn unknown_saved_sort_column_falls_back() {
        let d = parse_data(r#"{"settings":{"sort_col":"bogus"},"projects":[]}"#).unwrap();
        assert_eq!(d.settings.sort_col, "");
    }
}

mod v24_tests {
    use super::*;

    #[test]
    fn missing_repo_and_server_errors() {
        for inc in [true, false] {
            let net = MockNet::new(Err(GitHubError::not_found()));
            assert_eq!(fetch_latest_for(&net, "", None, "o", "r", "", inc), Err(GitHubError::NotFound(NOT_FOUND_CHECK.into())));
            let net = MockNet::new(Err(GitHubError::not_found())).on("/repos/o/r/releases?", Ok(json!([]))).on("/repos/o/r/tags", Ok(json!([])));
            assert_eq!(fetch_latest_for(&net, "", None, "o", "r", "", inc), Ok(None));
        }
        // another host: a 404 is reported the same way
        let net = MockNet::new(Ok(String::new()));
        assert_eq!(fetch_latest_for(&net, "codeberg.org", Some("gitea"), "o", "r", "", true), Err(GitHubError::not_found_check()));
        assert_eq!(GitHubError::server_down(521).to_string(), "Server down (HTTP 521). Try later.");
        // a failed check keeps the last known release and recovers later
        let mut p = proj("o", "r");
        p.fmt = Some(2);
        p.latest = Some(rel(1, "v1", "2026-01-01"));
        p.seen_id = Some(Id::Int(1));
        apply_result(&mut p, None, Some(NOT_FOUND_CHECK.into()), "t1");
        assert_eq!(p.latest.as_ref().unwrap().tag, "v1");
        assert_eq!(status_kind(&p), "error");
        let keep = p.latest.clone();
        apply_result(&mut p, keep, None, "t2");
        assert_eq!(status_kind(&p), "ok");
    }

    #[test]
    fn favorites() {
        let mut p = proj("a", "b");
        assert!(!p.favorite);
        assert!(!serde_json::to_string(&p).unwrap().contains("favorite"));
        p.favorite = true;
        p.custom_name = Some("Foo".into());
        assert_eq!(star_name(&p), "\u{2605} Foo");
        assert_eq!(display_name(&p), "Foo");
        assert!(serde_json::to_string(&p).unwrap().contains("\"favorite\":true"));
        let q = proj("c", "d");
        let both = vec![p.clone(), q.clone()];
        assert_eq!(filter_matches(&both, "", "favorite"), vec![true, false]);
        assert_eq!(filter_matches(&both, "\u{2605}", "all"), vec![false, false]); // the star is not searchable
        assert_eq!(filter_matches(&both, "foo", "favorite"), vec![true, false]);
        assert_eq!(filter_matches(&both, "d", "favorite"), vec![false, false]);
        assert_eq!(STATUS_FILTERS[0].0, "all");
        assert_eq!(STATUS_FILTERS[1].0, "favorite");
        // import / load: only a real `true` counts
        for (v, want) in [(json!(true), true), (json!(false), false), (json!("yes"), false), (json!(1), false)] {
            let n = normalize_project(&json!({"owner": "a", "repo": "b", "favorite": v})).unwrap();
            assert_eq!(n.favorite, want);
        }
    }

    #[test]
    fn window_validation() {
        let mon2 = [(0, 0, 1920, 1040), (1920, 0, 3840, 1040)];
        let w = WindowState { x: 2000, y: 100, w: 1200, h: 600, maximized: true };
        assert_eq!(fit_window(&w, &mon2, 700, 340, 1.0), (Some(2000), Some(100), 1200, 600));
        // second monitor unplugged: position dropped, size kept
        assert_eq!(fit_window(&w, &mon2[..1], 700, 340, 1.0), (None, None, 1200, 600));
        let at = |x, y, ww, hh| WindowState { x, y, w: ww, h: hh, maximized: false };
        assert_eq!(fit_window(&at(100, 1030, 800, 500), &mon2[..1], 700, 340, 1.0).0, None); // title bar off the bottom
        assert_eq!(fit_window(&at(100, 900, 800, 500), &mon2[..1], 700, 340, 1.0).0, Some(100)); // body hangs off, title bar visible
        assert_eq!(fit_window(&at(1900, 100, 800, 500), &mon2[..1], 700, 340, 1.0).0, None); // 20 px sliver
        let r = fit_window(&at(0, 0, 300, 200), &mon2, 700, 340, 1.0);
        assert_eq!((r.2, r.3), (700, 340));
        let r = fit_window(&at(0, 0, 9000, 9000), &mon2, 700, 340, 1.0);
        assert_eq!((r.2, r.3), (1920, 1040));
        let r = fit_window(&at(0, 0, 1200, 600), &mon2, 700, 340, 1.5);
        assert_eq!((r.2, r.3), (1800, 900));
        let left = [(0, 0, 1920, 1040), (-1920, 0, 0, 1040)];
        assert_eq!(fit_window(&at(-1500, 50, 800, 500), &left, 700, 340, 1.0).0, Some(-1500));
        assert_eq!(fit_window(&w, &[], 700, 340, 1.0).0, None);
        // untrusted input
        assert_eq!(normalize_window(Some(&json!({"x": 1, "y": 2, "w": 500, "h": 400}))), Some(WindowState { x: 1, y: 2, w: 500, h: 400, maximized: false }));
        assert_eq!(normalize_window(Some(&json!({"x": "a", "y": 2, "w": 500, "h": 400}))), None);
        assert_eq!(normalize_window(Some(&json!({"x": 1, "y": 2, "w": 10, "h": 400}))), None);
        assert_eq!(normalize_window(Some(&json!({"x": 10_000_000_000i64, "y": 2, "w": 500, "h": 400}))), None);
        assert_eq!(normalize_window(Some(&json!([1]))), None);
        assert_eq!(normalize_window(None), None);
    }

    #[test]
    fn window_round_trip_in_settings() {
        let mut d = Data::default();
        d.settings.window = Some(WindowState { x: -5, y: 7, w: 1200, h: 600, maximized: true });
        let text = data_to_json(&d);
        assert_eq!(parse_data(&text).unwrap().settings.window, d.settings.window);
        assert!(!data_to_json(&Data::default()).contains("window"));
        let bad = text.replace("\"x\": -5", "\"x\": \"no\"");
        assert_eq!(parse_data(&bad).unwrap().settings.window, None);
    }
}

mod tag_tests {
    use super::*;

    fn tagged(repo: &str, tags: &[&str]) -> Project {
        let mut p = proj("o", repo);
        p.tags = clean_tags(tags.iter().copied());
        p
    }

    fn names(ps: &[Project], q: &str, k: &str) -> Vec<String> {
        ps.iter().zip(filter_matches(ps, q, k)).filter(|(_, m)| *m).map(|(p, _)| p.repo.clone()).collect()
    }

    #[test]
    fn cleaning_and_parsing() {
        assert_eq!(parse_tags("emulator, Windows,  tools ,,"), vec!["emulator", "tools", "Windows"]);
        assert_eq!(parse_tags("a; b\nc"), vec!["a", "b", "c"]);
        assert_eq!(parse_tags("Tools, tools, TOOLS"), vec!["Tools"]); // first spelling wins
        assert_eq!(parse_tags("  retro   games  "), vec!["retro games"]);
        assert!(parse_tags(" , ; ").is_empty());
        assert_eq!(clean_tag(&"x".repeat(50)).chars().count(), MAX_TAG_LEN);
        let many: Vec<String> = (0..30).map(|i| format!("t{:02}", i)).collect();
        assert_eq!(parse_tags(&many.join(",")).len(), MAX_TAGS);
    }

    #[test]
    fn stored_only_when_present_and_cleaned_on_load() {
        let p = tagged("r", &["b", "a"]);
        let v = serde_json::to_value(&p).unwrap();
        assert_eq!(v["tags"], json!(["a", "b"]));
        assert!(serde_json::to_value(proj("o", "r")).unwrap().get("tags").is_none());
        let raw = json!({"owner": "o", "repo": "r", "tags": ["  x ", 5, "", "X", "y,z"]});
        assert_eq!(normalize_project(&raw).unwrap().tags, vec!["x", "y z"]);
        assert!(normalize_project(&json!({"owner": "o", "repo": "r", "tags": "x"})).unwrap().tags.is_empty());
        // survives a save / load round trip
        let mut d = Data::default();
        d.projects.push(tagged("r", &["emu"]));
        assert_eq!(parse_data(&data_to_json(&d)).unwrap().projects[0].tags, vec!["emu"]);
    }

    #[test]
    fn search_and_filter() {
        let ps = vec![tagged("one", &["emulator", "windows"]), tagged("two", &["tools"]), tagged("three", &[]), tagged("four", &["Emulators"])];
        // plain words also match tags (substring, any case)
        assert_eq!(names(&ps, "EMUL", "all"), vec!["one", "four"]);
        // tag: needs the exact tag
        assert_eq!(names(&ps, "tag:emulator", "all"), vec!["one"]);
        assert_eq!(names(&ps, "tag:Emulator tag:windows", "all"), vec!["one"]);
        assert_eq!(names(&ps, "tag:", "all").len(), 0); // "tag:" alone is just text
        // Show menu values
        assert_eq!(names(&ps, "", "tag:TOOLS"), vec!["two"]);
        assert_eq!(names(&ps, "", "untagged"), vec!["three"]);
        assert_eq!(names(&ps, "four", "tag:emulator"), Vec::<String>::new());
        assert_eq!(filter_kind_text("untagged"), "No tags");
        assert_eq!(filter_kind_text("tag:emu"), "Tag: emu");
        assert_eq!(filter_kind_text("tag:abcdefghijklmnopqrstu"), "Tag: abcdefghijklmnop\u{2026}");
        assert_eq!(filter_kind_text("error"), "Errors");
    }

    #[test]
    fn sorting_by_tags_keeps_untagged_last() {
        let ps = vec![tagged("c", &[]), tagged("b", &["zeta"]), tagged("a", &[]), tagged("d", &["Alpha", "beta"]), tagged("e", &["alpha"])];
        let order = |asc| sort_order(&ps, "tags", asc).into_iter().map(|i| ps[i].repo.clone()).collect::<Vec<_>>();
        assert_eq!(order(true), vec!["e", "d", "b", "a", "c"]);
        assert_eq!(order(false), vec!["b", "d", "e", "a", "c"]);
        assert!(SORTABLE.contains(&"tags"));
        assert_eq!(parse_data(r#"{"settings": {"sort_col": "tags"}}"#).unwrap().settings.sort_col, "tags");
    }

    #[test]
    fn listing_and_editing() {
        let ps = vec![tagged("a", &["emu", "win"]), tagged("b", &["Emu", "linux"]), tagged("c", &[])];
        assert_eq!(all_tags(&ps), vec![("emu".to_string(), 2), ("linux".to_string(), 1), ("win".to_string(), 1)]);
        let sel: Vec<&Project> = ps.iter().take(2).collect();
        assert_eq!(common_tags(&sel), vec!["emu"]);
        assert!(common_tags(&[]).is_empty());
        assert_eq!(tags_label(&ps[0]), "emu, win");

        // one project: the box replaces the tags
        let mut p = ps[0].clone();
        let before = p.tags.clone();
        assert!(apply_tag_edit(&mut p, &before, &parse_tags("win, new")));
        assert_eq!(p.tags, vec!["new", "win"]);
        let before = p.tags.clone();
        assert!(!apply_tag_edit(&mut p, &before, &parse_tags("new, win")));

        // several projects: shown = common tags; removing "emu" and adding "x" keeps the others
        let shown = common_tags(&sel);
        let typed = parse_tags("x");
        let (mut a, mut b) = (ps[0].clone(), ps[1].clone());
        assert!(apply_tag_edit(&mut a, &shown, &typed));
        assert!(apply_tag_edit(&mut b, &shown, &typed));
        assert_eq!(a.tags, vec!["win", "x"]);
        assert_eq!(b.tags, vec!["linux", "x"]);
        // a new spelling of an existing tag replaces it
        let mut c = ps[1].clone();
        assert!(apply_tag_edit(&mut c, &["Emu".into()], &parse_tags("EMU")));
        assert_eq!(c.tags, vec!["EMU", "linux"]);
    }

    #[test]
    fn chip_fitting() {
        let more = |n: usize| if n < 10 { 50 } else { 58 }; // "+2 more" is about 50 px wide
        let w = [60, 60, 40, 80]; // e.g. Android, Gaming, Thor, Dual Screen
        // everything fits (no label needed): 60+60+40+80 + 3 gaps of 4 = 252
        assert_eq!(fit_chips(&w, 4, 252, more), 4);
        // one pixel short: the label takes the room of the last chips
        assert_eq!(fit_chips(&w, 4, 251, more), 3); // 60+4+60+4+40+4 + 50 = 222
        assert_eq!(fit_chips(&w, 4, 200, more), 2); // "Android, Gaming +2 more" = 178
        assert_eq!(fit_chips(&w, 4, 120, more), 1);
        assert_eq!(fit_chips(&w, 4, 100, more), 0); // not even one chip plus the label
        assert_eq!(fit_chips(&[], 4, 100, more), 0);
        assert_eq!(fit_chips(&[60], 4, 60, more), 1);
        assert_eq!(fit_chips(&[60], 4, 59, more), 0);
        assert_eq!(more_label(2), "+2 more");
    }

    #[test]
    fn tag_colours_are_stable() {
        assert_eq!(tag_color("Gaming"), tag_color("gaming"));
        assert!(tag_color("x") < TAG_COLORS);
        // fixed hash, not a per-run random one: the same tag keeps its colour across starts
        assert_eq!(tag_color("android"), tag_color("ANDROID"));
        let slots: std::collections::HashSet<usize> = ["android", "gaming", "thor", "dual screen", "tools", "emulator", "windows", "linux"].iter().map(|t| tag_color(t)).collect();
        assert!(slots.len() >= 4, "colours should vary between tags: {:?}", slots);
    }

    #[test]
    fn tags_only_search() {
        let ps = vec![tagged("a", &["Thor", "Android"]), tagged("b", &["Thoroughbred"]), tagged("c", &["Dual Screen", "android"]), tagged("d", &[])];
        let names = |q: &str, k: &str| ps.iter().zip(filter_matches_mode(&ps, q, k, true)).filter(|(_, m)| *m).map(|(p, _)| p.repo.clone()).collect::<Vec<_>>();
        assert_eq!(names("thor", "all"), vec!["a"]); // a whole tag: exact
        assert_eq!(names("tho", "all"), vec!["a", "b"]); // still typing: contains
        assert_eq!(names("android, dual screen", "all"), vec!["c"]); // every term must match
        assert_eq!(names("ANDROID", "all"), vec!["a", "c"]);
        assert_eq!(names("", "all"), vec!["a", "b", "c", "d"]);
        assert_eq!(names("", "untagged"), vec!["d"]);
        assert_eq!(names("a", "all"), vec!["a", "c"]); // names are not searched: repo "b" has no tag with an "a"
        assert!(names("c", "all").contains(&"c".to_string())); // "c" is in "Dual sCreen"
        assert_eq!(names("zzz", "all"), Vec::<String>::new());
        assert_eq!(tag_terms(" a ,, Dual   Screen ,"), vec!["a", "dual screen"]);
    }

    #[test]
    fn suggestions_and_completion() {
        let ps = vec![tagged("a", &["Thor", "Android"]), tagged("b", &["Thoroughbred", "Android"]), tagged("c", &["Gaming"])];
        let names = |q: &str| tag_suggestions(&ps, q).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
        assert_eq!(names(""), vec!["Android", "Gaming", "Thor", "Thoroughbred"]);
        assert_eq!(names("tho"), vec!["Thor", "Thoroughbred"]);
        assert_eq!(names("android, "), vec!["Gaming", "Thor", "Thoroughbred"]); // already typed: left out
        assert_eq!(names("android, g"), vec!["Gaming", "Thoroughbred"]); // contains "g"
        assert_eq!(names("android, ga"), vec!["Gaming"]);
        assert_eq!(tag_suggestions(&ps, "andr")[0], ("Android".to_string(), 2));
        assert_eq!(complete_tag_query("tho", "Thor"), "Thor");
        assert_eq!(complete_tag_query("Android ,  ga", "Gaming"), "Android, Gaming");
    }

    #[test]
    fn pill_text_is_centred_on_the_capitals() {
        // Measured with GDI, Segoe UI 9 pt at 200%: the line is 32 px tall and a capital's ink
        // covers rows 9..=25 of it; the pill is 39 px tall. DT_VCENTER put the line top 3 px down
        // (cap centre 1 px below the pill centre); the capitals must be centred exactly.
        let top = pill_text_top(20, 39, 9, 25);
        assert_eq!(top, 22);
        let cap_centre = (top + 9) as f64 + (25 - 9 + 1) as f64 / 2.0;
        assert_eq!(cap_centre, 20.0 + 39.0 / 2.0);
        // 100%: line 15 px, caps on rows 3..=11, pill 19 px: already centred, stays so
        assert_eq!(pill_text_top(20, 19, 3, 11), 22);
        // a half pixel left over goes up
        assert_eq!(pill_text_top(0, 20, 3, 11), 2);
        // a pill smaller than the line still centres (top may be above the pill)
        assert_eq!(pill_text_top(10, 8, 3, 11), 6);
    }

    #[test]
    fn ink_row_scan() {
        let ink = [false, false, true, true, false, true, false];
        assert_eq!(ink_rows(7, |y| ink[y as usize]), Some((2, 5)));
        assert_eq!(ink_rows(3, |_| false), None);
        assert_eq!(ink_rows(0, |_| true), None);
    }

    #[test]
    fn renaming_a_tag_everywhere() {
        let mut ps = vec![tagged("a", &["Gaming", "Android"]), tagged("b", &["gaming"]), tagged("c", &["Tools"]), tagged("d", &[])];
        assert_eq!(rename_tag(&mut ps, "GAMING", "Games"), 2);
        assert_eq!(ps[0].tags, vec!["Android", "Games"]);
        assert_eq!(ps[1].tags, vec!["Games"]);
        assert_eq!(ps[2].tags, vec!["Tools"]); // untouched
        assert!(ps[3].tags.is_empty());
        // nothing left to rename
        assert_eq!(rename_tag(&mut ps, "gaming", "Games"), 0);
        // only the case changes
        assert_eq!(rename_tag(&mut ps, "games", "GAMES"), 2);
        assert_eq!(ps[1].tags, vec!["GAMES"]);
        // merging into an existing tag: no duplicates, one spelling everywhere
        let mut ps = vec![tagged("a", &["Gaming", "games"]), tagged("b", &["Games"]), tagged("c", &["Gaming"])];
        assert_eq!(rename_tag(&mut ps, "Gaming", "Games"), 2); // "b" already had exactly "Games"
        assert_eq!(ps.iter().map(|p| p.tags.clone()).collect::<Vec<_>>(), vec![vec!["Games"], vec!["Games"], vec!["Games"]]);
        // the new name is cleaned; an empty one changes nothing
        let mut ps = vec![tagged("a", &["x"])];
        assert_eq!(rename_tag(&mut ps, "x", "  New,  name "), 1);
        assert_eq!(ps[0].tags, vec!["New name"]);
        assert_eq!(rename_tag(&mut ps, "new name", " , "), 0);
        assert_eq!(ps[0].tags, vec!["New name"]);
    }

    #[test]
    fn renaming_updates_a_tag_search() {
        assert_eq!(rename_in_query("gaming", "Gaming", "Games"), "Games");
        assert_eq!(rename_in_query("Android ,  GAMING", "gaming", "Games"), "Android, Games");
        assert_eq!(rename_in_query("gam", "gaming", "Games"), "gam"); // a partial term is left alone
        assert_eq!(rename_in_query("", "gaming", "Games"), "");
    }

    #[test]
    fn picked_tag_colours() {
        let mut picked = std::collections::BTreeMap::new();
        let auto = tag_color("Gaming");
        assert_eq!(tag_slot("Gaming", &picked), auto);
        set_tag_color(&mut picked, "Gaming", Some(10));
        assert_eq!(tag_slot("gaming", &picked), 10); // any case
        assert_eq!(tag_slot("GAMING", &picked), 10);
        set_tag_color(&mut picked, "gaming", None);
        assert_eq!(tag_slot("Gaming", &picked), auto);
        set_tag_color(&mut picked, "x", Some(99)); // not a colour: back to automatic
        assert!(picked.is_empty());
        // automatic colours stay within the first TAG_COLORS (existing tags keep their colour)
        assert!(["a", "b", "c", "dual screen", "zz"].iter().all(|t| tag_color(t) < TAG_COLORS));
        assert_eq!(TAG_COLOR_NAMES.len(), 12);
    }

    #[test]
    fn colours_follow_a_rename_and_survive_saving() {
        let mut picked = std::collections::BTreeMap::new();
        set_tag_color(&mut picked, "Gaming", Some(2));
        move_tag_color(&mut picked, "Gaming", "Games", false);
        assert_eq!(picked.get("games"), Some(&2));
        assert!(!picked.contains_key("gaming"));
        // merged into a tag with its own colour: that colour wins
        set_tag_color(&mut picked, "Tools", Some(5));
        move_tag_color(&mut picked, "Games", "Tools", true);
        assert_eq!(picked.get("tools"), Some(&5));
        assert!(!picked.contains_key("games"));
        // merged into a tag without a colour: the old colour carries over
        set_tag_color(&mut picked, "Old", Some(7));
        move_tag_color(&mut picked, "Old", "Plain", true);
        assert_eq!(picked.get("plain"), Some(&7));
        // case-only rename: nothing moves
        move_tag_color(&mut picked, "Plain", "PLAIN", false);
        assert_eq!(picked.get("plain"), Some(&7));

        let mut d = Data::default();
        d.settings.tag_colors = picked.clone();
        let text = data_to_json(&d);
        assert_eq!(parse_data(&text).unwrap().settings.tag_colors, picked);
        assert!(!data_to_json(&Data::default()).contains("tag_colors"));
        // untrusted values are dropped, keys cleaned
        let raw = r#"{"settings": {"tag_colors": {" Mixed  Case ": 3, "bad": 12, "neg": -1, "str": "2", "": 1}}}"#;
        let got = parse_data(raw).unwrap().settings.tag_colors;
        assert_eq!(got.into_iter().collect::<Vec<_>>(), vec![("mixed case".to_string(), 3)]);
    }

    #[test]
    fn swatch_shape() {
        let (w, h) = (20, 10);
        let c = pill_coverage(w, h);
        assert_eq!(c.len(), w * h);
        assert_eq!(c[0], 0); // corner: outside
        assert_eq!(c[5 * w + 10], 255); // middle: inside
        assert!(c[w + 1] > 0 && c[w + 1] < 255); // on the curve of a rounded end: partly covered (smooth edge)
        assert_eq!(c[5 * w + 3], c[5 * w + w - 4]); // left and right ends match
    }

    #[test]
    fn update_highlight_setting() {
        assert_eq!(update_color_index(""), 0);
        assert_eq!(UPDATE_COLOR_NAMES[0], "Sky"); // the default
        assert_eq!(update_color_index("Green"), 1);
        assert_eq!(update_color_index("Yellow"), 2);
        assert_eq!(update_color_index(" BLUE "), 3);
        assert_eq!(update_color_index("nonsense"), 0);
        assert_eq!(clean_update_color("Sky"), "");
        assert_eq!(clean_update_color("Green"), "green");
        assert_eq!(clean_update_color("Purple"), "purple");
        assert_eq!(clean_update_color("???"), "");
        for n in UPDATE_COLOR_NAMES {
            assert_eq!(update_color_index(clean_update_color(n)), update_color_index(n));
        }
        // stored only when not the default, read back, cleaned when wrong
        assert!(!data_to_json(&Data::default()).contains("update_color"));
        let mut d = Data::default();
        d.settings.update_color = clean_update_color("Teal").to_string();
        assert_eq!(parse_data(&data_to_json(&d)).unwrap().settings.update_color, "teal");
        assert_eq!(parse_data(r#"{"settings": {"update_color": "Orange"}}"#).unwrap().settings.update_color, "orange");
        assert_eq!(parse_data(r#"{"settings": {"update_color": "chartreuse"}}"#).unwrap().settings.update_color, "");
        assert_eq!(parse_data(r#"{"settings": {"update_color": 5}}"#).unwrap().settings.update_color, "");
    }

    #[test]
    fn import_combines_tags_and_brings_colours() {
        let mut mine = vec![tagged("a", &["Gaming"]), tagged("b", &[])];
        let theirs = vec![tagged("a", &["gaming", "Android"]), tagged("b", &["Tools"]), tagged("c", &["New"])];
        assert_eq!(merge_tags_from(&mut mine, &theirs), 2);
        assert_eq!(mine[0].tags, vec!["Android", "Gaming"]); // my spelling kept, theirs added
        assert_eq!(mine[1].tags, vec!["Tools"]);
        assert_eq!(merge_tags_from(&mut mine, &theirs), 0); // nothing new the second time
        assert_eq!(merge_projects(&mut mine, theirs), 1); // "c" is new

        let mut colors = std::collections::BTreeMap::new();
        set_tag_color(&mut colors, "Gaming", Some(4));
        set_tag_color(&mut colors, "Unused", Some(1));
        let v = build_export(&mine, &Settings { tag_colors: colors.clone(), ..Settings::default() }, "2026-11-28T00:00:00");
        let got = parse_import_colors(&v);
        assert_eq!(got.into_iter().collect::<Vec<_>>(), vec![("gaming".to_string(), 4)]); // only tags in the export
        assert!(build_export(&mine, &Settings::default(), "x").get("tag_colors").is_none());
        // the export still imports as a project list
        assert_eq!(parse_import(&v).unwrap().0.len(), 3);

        let mut mine_c = std::collections::BTreeMap::new();
        set_tag_color(&mut mine_c, "gaming", Some(0));
        let mut inc = std::collections::BTreeMap::new();
        set_tag_color(&mut inc, "gaming", Some(4));
        set_tag_color(&mut inc, "tools", Some(2));
        assert_eq!(merge_tag_colors(&mut mine_c, &inc, false), 1); // merge: only the missing one
        assert_eq!(mine_c.get("gaming"), Some(&0));
        assert_eq!(merge_tag_colors(&mut mine_c, &inc, true), 1); // replace: theirs win
        assert_eq!(mine_c.get("gaming"), Some(&4));
    }

    #[test]
    fn deleting_a_tag_everywhere() {
        let mut ps = vec![tagged("a", &["Gaming", "Android"]), tagged("b", &["gaming"]), tagged("c", &["Tools"])];
        assert_eq!(delete_tag(&mut ps, "GAMING"), 2);
        assert_eq!(ps[0].tags, vec!["Android"]);
        assert!(ps[1].tags.is_empty());
        assert_eq!(ps[2].tags, vec!["Tools"]);
        assert_eq!(delete_tag(&mut ps, "gaming"), 0);
        assert_eq!(remove_from_query("Android, gaming", "Gaming"), "Android");
        assert_eq!(remove_from_query("gaming", "Gaming"), "");
        assert_eq!(remove_from_query("gam", "Gaming"), "gam");
    }

    #[test]
    fn tag_update_counts() {
        let mut a = tagged("a", &["Gaming", "Android"]);
        a.latest = Some(rel(2, "v2", "2026-01-01"));
        a.seen_id = Some(Id::Int(1)); // has an update
        let b = tagged("b", &["gaming"]);
        let got = all_tags_with_updates(&[a, b]);
        assert_eq!(got, vec![("Android".to_string(), 1, 1), ("Gaming".to_string(), 2, 1)]);
    }

    #[test]
    fn topics_are_stored_and_refreshed() {
        let raw = json!({"owner": "o", "repo": "r", "topics": ["Rust", "game-engine", 5, ""]});
        let p = normalize_project(&raw).unwrap();
        assert_eq!(p.topics, vec!["game-engine", "Rust"]);
        assert!(serde_json::to_value(proj("o", "x")).unwrap().get("topics").is_none());
        assert_eq!(topics_from(Some(&json!(["b", "a"]))), vec!["a", "b"]);
        assert!(topics_from(Some(&json!("x"))).is_empty());
        // star sync: new projects carry topics; existing ones get theirs refreshed
        let star = |full: &str, topics: &[&str]| RepoInfo { owner: full.split('/').next().unwrap().into(), repo: full.split('/').nth(1).unwrap().into(), title: String::new(), description: String::new(), html_url: String::new(), host: None, kind: None, topics: topics.iter().map(|t| t.to_string()).collect() };
        let mut existing = vec![proj("o", "old")];
        let starred = vec![star("o/old", &["cli"]), star("o/new", &["emulator"])];
        let plan = plan_star_sync(&existing, &starred);
        assert_eq!(plan.new[0].topics, vec!["emulator"]);
        assert_eq!(refresh_topics(&mut existing, &starred), 1);
        assert_eq!(existing[0].topics, vec!["cli"]);
        assert_eq!(refresh_topics(&mut existing, &starred), 0);
    }

    #[test]
    fn search_mode_and_topic_settings_roundtrip() {
        let mut d = Data::default();
        assert!(!data_to_json(&d).contains("search_tags"));
        d.settings.search_tags = true;
        d.settings.topics_as_tags = true;
        let back = parse_data(&data_to_json(&d)).unwrap().settings;
        assert!(back.search_tags && back.topics_as_tags);
        assert!(!parse_data(r#"{"settings": {"search_tags": "yes"}}"#).unwrap().settings.search_tags);
    }

    #[test]
    fn repo_topics_from_api_answers() {
        let net = MockNet::new(Err(GitHubError::Other("no feed".into())))
            .on("/repos/o/r", Ok(json!({"full_name": "o/r", "name": "r", "topics": ["emulator", "rust"]})));
        assert_eq!(fetch_repo_info(&net, "o", "r", "").unwrap().topics, vec!["emulator", "rust"]);
    }
}

// ---------------------------------------------------------------------------
// v2.6: token storage, unknown fields, min_version, renames, duplicates, auto-tag rules
// ---------------------------------------------------------------------------
mod v26 {
    use super::*;

    fn p(owner: &str, repo: &str, desc: &str) -> Project {
        normalize_project(&json!({"owner": owner, "repo": repo, "description": desc})).unwrap()
    }

    fn with_url(mut p: Project, url: &str, date: &str) -> Project {
        p.latest = Some(Release { id: Id::Int(1), tag: "v1".into(), name: String::new(), published_at: date.into(), url: url.into(), prerelease: false, source: "feed".into() });
        p
    }

    #[test]
    fn base64_round_trip() {
        for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            assert_eq!(base64_decode(&base64_encode(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        let bytes: Vec<u8> = (0..=255).collect();
        assert_eq!(base64_decode(&base64_encode(&bytes)).unwrap(), bytes);
        assert_eq!(base64_decode("Zm9v!"), None);
        assert_eq!(base64_decode("Z"), None);
    }

    #[test]
    fn token_never_written_in_plain_text() {
        let mut d = Data::default();
        d.settings.token = "github_pat_secret".into();
        d.settings.token_protected = base64_encode(b"blob");
        let text = data_to_json(&d);
        assert!(!text.contains("github_pat_secret"));
        assert!(text.contains("\"token_protected\": \"YmxvYg==\""));
        // an old file with a plain token is still read (the GUI then saves it encrypted)
        let old = parse_data(r#"{"settings": {"token": "abc"}, "projects": []}"#).unwrap();
        assert_eq!(old.settings.token, "abc");
        assert!(old.settings.token_protected.is_empty());
        let back = parse_data(&text).unwrap();
        assert_eq!(back.settings.token_protected, "YmxvYg==");
        assert!(back.settings.token.is_empty());
        // junk in token_protected is dropped
        assert!(parse_data(r#"{"settings": {"token_protected": "not base64!"}}"#).unwrap().settings.token_protected.is_empty());
    }

    #[test]
    fn unknown_fields_survive_a_round_trip() {
        let text = r#"{
            "min_version": "2.6.0", "future_top": [1, 2],
            "settings": {"theme": "dark", "future_setting": {"a": true}},
            "projects": [{"owner": "o", "repo": "r", "future_flag": true, "notes": "hello",
                          "latest": {"id": 1, "tag": "v1", "url": "https://github.com/o/r/releases/tag/v1"}}]
        }"#;
        let d = parse_data(text).unwrap();
        assert_eq!(d.projects[0].extra.get("future_flag"), Some(&json!(true)));
        assert_eq!(d.projects[0].extra.get("notes"), Some(&json!("hello")));
        assert!(!d.projects[0].extra.contains_key("owner"));
        assert_eq!(d.settings.extra.get("future_setting"), Some(&json!({"a": true})));
        assert_eq!(d.extra.get("future_top"), Some(&json!([1, 2])));
        let again = parse_data(&data_to_json(&d)).unwrap();
        assert_eq!(again.projects, d.projects);
        assert_eq!(again.settings.extra, d.settings.extra);
        assert_eq!(again.extra, d.extra);
        // known fields never end up in `extra` (no duplicate keys when written)
        let v: Value = serde_json::from_str(&data_to_json(&d)).unwrap();
        assert_eq!(v["projects"][0]["owner"], json!("o"));
        assert_eq!(v["min_version"], json!(DATA_MIN_VERSION));
    }

    #[test]
    fn unknown_fields_are_capped() {
        let mut o = serde_json::Map::new();
        o.insert("owner".into(), json!("o"));
        o.insert("repo".into(), json!("r"));
        for i in 0..60 {
            o.insert(format!("k{}", i), json!(i));
        }
        assert!(normalize_project(&Value::Object(o)).unwrap().extra.is_empty());
        let big = normalize_project(&json!({"owner": "o", "repo": "r", "blob": "x".repeat(40_000)})).unwrap();
        assert!(big.extra.is_empty());
    }

    #[test]
    fn min_version_decides_who_may_save() {
        assert!(can_save("", "2.6.0"));
        assert!(can_save("2.6.0", "2.6.0"));
        assert!(can_save("2.6.0", "2.10.0"));
        assert!(!can_save("2.7.0", "2.6.0"));
        assert!(!can_save("3.0.0", "2.99.99"));
        assert!(can_save("v2.5", "2.5.0"));
        // this version must be able to save what it writes itself
        assert!(can_save(DATA_MIN_VERSION, DATA_FORMAT_VERSION));
        let d = parse_data(r#"{"min_version": "9.0.0", "projects": []}"#).unwrap();
        assert_eq!(d.file_min_version, "9.0.0");
        assert!(!can_save(&d.file_min_version, DATA_FORMAT_VERSION));
        // the file format number is separate from the app's version: RepoRoost 1.x still saves
        // files written by the 2.6 builds
        assert!(can_save("2.6.0", DATA_FORMAT_VERSION));
        assert!(APP_VERSION.starts_with("1."));
    }

    #[test]
    fn renamed_repositories_are_moved() {
        let mut list = vec![
            with_url(p("Old", "Name", ""), "https://github.com/New/Better/releases/tag/v1", "2026-01-01"),
            with_url(p("a", "b", ""), "https://github.com/A/B/releases/tag/v1", "2026-01-01"), // case only
            with_url(p("x", "y", ""), "https://github.com/z/w/releases/tag/v1", "2026-01-01"),
            p("z", "w", ""),
        ];
        assert_eq!(renamed_target(&list[0]), Some(("New".into(), "Better".into())));
        assert_eq!(renamed_target(&list[1]), None);
        let moved = fix_renames(&mut list);
        assert_eq!(moved, vec![("Old/Name".to_string(), "New/Better".to_string())]);
        assert_eq!((list[0].owner.as_str(), list[0].repo.as_str(), list[0].title.as_str()), ("New", "Better", "Better"));
        assert_eq!(list[0].html_url, "https://github.com/New/Better");
        // x/y points at z/w, which is listed: not moved, but a duplicate
        assert_eq!(list[2].owner, "x");
        assert_eq!(find_duplicates(&list, &[]), vec![vec![2, 3]]);
        // other hosts are never moved
        let mut gl = normalize_project(&json!({"owner": "o", "repo": "r", "host": "gitlab.com", "kind": "gitlab"})).unwrap();
        gl = with_url(gl, "https://gitlab.com/x/y/-/releases/v1", "2026-01-01");
        assert_eq!(renamed_target(&gl), None);
    }

    #[test]
    fn duplicates_by_name_and_description() {
        let desc = "Bloodborne running natively on Windows 10/11 with a launcher";
        let list = vec![
            p("a", "bloodborne_pc", desc),
            p("b", "Bloodborne_PC", "something else entirely, long enough to count"),
            p("c", "other", desc),
            p("d", "unique", "short"),
            p("e", "unique2", "short"),
        ];
        assert_eq!(find_duplicates(&list, &[]), vec![vec![0, 1, 2]]);
        // short descriptions do not count
        assert!(find_duplicates(&list[3..], &[]).is_empty());
        // "Not duplicates"
        let mut ign = Vec::new();
        assert_eq!(ignore_duplicates(&mut ign, &["a/bloodborne_pc".into(), "b/bloodborne_pc".into(), "c/other".into()]), 3);
        assert_eq!(ignore_duplicates(&mut ign, &["c/other".into(), "a/bloodborne_pc".into()]), 0);
        assert!(find_duplicates(&list, &ign).is_empty());
        assert_eq!(normalize_dup_ignored(Some(&json!(ign.clone()))), ign);
        assert_eq!(normalize_dup_ignored(Some(&json!(["B|A", "nopipe", "|x"]))), vec!["a|b".to_string()]);
        // the filter and the grouped order
        let shown = filter_matches_with(&list, "", "duplicate", false, &[]);
        assert_eq!(shown, vec![true, true, true, false, false]);
        assert_eq!(duplicate_order(&[vec![0, 2], vec![1, 3]], &[3, 2, 1, 0]), vec![3, 1, 2, 0]);
    }

    #[test]
    fn merging_duplicates() {
        let mut a = with_url(p("old", "game", ""), "https://github.com/new/game/releases/tag/v1", "2026-01-01");
        a.tags = vec!["Games".into()];
        a.favorite = true;
        a.custom_name = Some("My Game".into());
        let mut b = with_url(p("new", "game", ""), "https://github.com/new/game/releases/tag/v1", "2026-01-01");
        b.tags = vec!["Port".into()];
        b.starred = true;
        let mut list = vec![a, b, p("x", "y", "")];
        let (kept, removed) = merge_duplicates(&mut list, &["old/game".into(), "new/game".into()]).unwrap();
        assert_eq!(kept, "new/game"); // the one the release link points at
        assert_eq!(removed, vec!["old/game".to_string()]);
        assert_eq!(list.len(), 2);
        let k = list.iter().find(|p| p.owner == "new").unwrap();
        assert_eq!(k.tags, vec!["Games".to_string(), "Port".to_string()]);
        assert!(k.favorite);
        assert!(!k.starred); // one of them was added by hand
        assert_eq!(k.custom_name.as_deref(), Some("My Game"));
        assert!(merge_duplicates(&mut list, &["x/y".into()]).is_none());
        // without a link: the newest release wins
        let mut l2 = vec![with_url(p("a", "r", ""), "https://github.com/a/r/x", "2026-01-01"), with_url(p("b", "r", ""), "https://github.com/b/r/x", "2026-05-01")];
        assert_eq!(merge_duplicates(&mut l2, &["a/r".into(), "b/r".into()]).unwrap().0, "b/r");
        // the user's choice wins
        let mut l3 = vec![with_url(p("a", "r", ""), "https://github.com/a/r/x", "2026-01-01"), with_url(p("b", "r", ""), "https://github.com/b/r/x", "2026-05-01")];
        assert_eq!(merge_duplicates_keeping(&mut l3, &["a/r".into(), "b/r".into()], Some("A/R")).unwrap().0, "a/r");
    }

    #[test]
    fn rules_text_round_trip_and_errors() {
        let text = "# comment\nPort, Games: Recomp*, static recompilation , native port\n\nDual Screen: dual screen, AYN Thor\nbad line\nTag:\n: words";
        let (rules, errors) = parse_rules_text(text);
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].tags, vec!["Games".to_string(), "Port".to_string()]);
        assert_eq!(rules[0].words, vec!["recomp*".to_string(), "static recompilation".into(), "native port".into()]);
        assert_eq!(errors.len(), 3);
        assert!(errors[0].starts_with("Line 5:"));
        let again = parse_rules_text(&rules_to_text(&rules)).0;
        assert_eq!(again, rules);
        // stored as JSON and read back
        let mut d = Data::default();
        d.settings.tag_rules = rules.clone();
        assert_eq!(parse_data(&data_to_json(&d)).unwrap().settings.tag_rules, rules);
        assert!(normalize_rules(Some(&json!([{"tags": [], "words": ["x"]}, {"tags": ["A"], "words": []}, "junk"]))).is_empty());

        // rules travel in an export, and also come from a whole projects.json
        let ex = build_export(&[], &Settings { tag_rules: rules.clone(), ..Settings::default() }, "x");
        assert_eq!(parse_import_rules(&ex), rules);
        assert!(build_export(&[], &Settings::default(), "x").get("tag_rules").is_none());
        assert_eq!(parse_import_rules(&serde_json::from_str::<Value>(&data_to_json(&d)).unwrap()), rules);
        assert!(parse_import_rules(&json!({"projects": []})).is_empty());

        // merging never drops a rule or a word; same tags in another case/order = the same rule
        let (mut mine, _) = parse_rules_text("Games, Port: recomp*
Emu: emulator");
        let (theirs, _) = parse_rules_text("port, games: native port, recomp*
Tools: cli");
        assert_eq!(merge_rules(&mut mine, &theirs), 2);
        assert_eq!(rules_to_text(&mine), "Games, Port: recomp*, native port
Emu: emulator
Tools: cli");
        assert_eq!(merge_rules(&mut mine, &theirs), 0);
    }

    #[test]
    fn rules_match_whole_words_and_prefixes() {
        let rules = parse_rules_text("Port, Games: recomp*, native port\nDual Screen: dual screen, ayn thor\nAI: ai").0;
        let mut a = p("o", "DQ9Recompiled", "Static recompilation of Dragon Quest IX");
        a.topics = vec!["dual-screen".into()];
        assert_eq!(rule_tags_for(&a, &rules), vec!["Dual Screen".to_string(), "Games".into(), "Port".into()]);
        // camel-case repository names are split into words
        assert_eq!(rule_tags_for(&p("o", "GSRecomp", ""), &rules), vec!["Games".to_string(), "Port".into()]);
        // whole words only: "ai" does not match "Ukraine" or "detail"
        assert!(rule_tags_for(&p("o", "r", "Detailed maps of Ukraine"), &rules).is_empty());
        assert_eq!(rule_tags_for(&p("o", "r", "An AI tool"), &rules), vec!["AI".to_string()]);
        // punctuation counts as a space
        assert_eq!(rule_tags_for(&p("o", "r", "For the AYN-Thor."), &rules), vec!["Dual Screen".to_string()]);
        // tags already there (any case) are not offered again; apply keeps the project's own tags
        let mut b = p("o", "r", "a native port");
        b.tags = vec!["games".into(), "Mine".into()];
        assert_eq!(rule_tags_for(&b, &rules), vec!["Port".to_string()]);
        assert!(apply_rules(&mut b, &rules));
        assert_eq!(b.tags, vec!["games".to_string(), "Mine".into(), "Port".into()]);
        assert!(!apply_rules(&mut b, &rules));
        let plan = plan_rules(&[p("o", "x", "native port"), p("o", "y", "nothing")], &rules);
        assert_eq!(plan, vec![(0, vec!["Games".to_string(), "Port".into()])]);
    }
}

mod progress {
    use super::*;

    #[test]
    fn check_progress_text_and_percent() {
        let mut p = CheckProgress { done: 0, total: 515, updates: 0, errors: 0 };
        assert_eq!(p.percent(), 0);
        assert_eq!(p.text(""), "Checking 1 of 515 (0%)");
        p.done = 123;
        assert_eq!(p.text("owner/repo"), "Checking 124 of 515 (23%) \u{b7} owner/repo");
        p.updates = 1;
        assert_eq!(p.text("a/b"), "Checking 124 of 515 (23%) \u{b7} a/b \u{b7} 1 update so far");
        p.updates = 3;
        p.errors = 1;
        assert!(p.text("a/b").ends_with("3 updates, 1 error so far"));
        p.updates = 0;
        p.errors = 2;
        assert!(p.text("a/b").ends_with("\u{b7} 2 errors so far"));
        p.done = 515;
        assert_eq!(p.percent(), 100);
        assert!(p.text("").starts_with("Checking 515 of 515 (100%)")); // never "516 of 515"
        assert_eq!(CheckProgress::default().percent(), 100); // nothing to check
    }

    #[test]
    fn star_progress_and_stop() {
        assert_eq!(star_progress_text("me", 1, 0), "Reading the starred repositories of me ...");
        assert_eq!(star_progress_text("me", 3, 200), "Reading the starred repositories of me: page 3 \u{b7} 200 so far");
        let page1: Vec<Value> = (0..100).map(|i| star(&format!("o/r{}", i))).collect();
        let page2: Vec<Value> = (0..100).map(|i| star(&format!("p/r{}", i))).collect();
        let net = MockNet::new(Err(GitHubError::not_found()))
            .on("/users/me/starred?per_page=100&page=1", Ok(Value::Array(page1)))
            .on("/users/me/starred?per_page=100&page=2", Ok(Value::Array(page2)))
            .on("/users/me/starred?per_page=100&page=3", Ok(json!([star("x/last")])));
        // every page is announced with the count read so far
        let mut seen = Vec::new();
        let r = fetch_starred_with(&net, "me", "", &mut |page, so_far| {
            seen.push((page, so_far));
            true
        })
        .unwrap();
        assert_eq!(r.len(), 201);
        assert_eq!(seen, vec![(1, 0), (2, 100), (3, 200)]);
        // stopping before page 2: an error, not a partial list, and page 2 is never requested
        let calls_before = net.calls.borrow().len();
        let r = fetch_starred_with(&net, "me", "", &mut |page, _| page < 2);
        assert!(matches!(r, Err(GitHubError::Other(m)) if m == "Stopped."));
        assert_eq!(net.calls.borrow().len() - calls_before, 1);
    }
}

mod remove_tag {
    use super::*;

    #[test]
    fn removes_only_from_the_given_projects() {
        let mut a = proj("o", "a");
        a.tags = vec!["Games".into(), "Port".into()];
        let mut b = proj("o", "b");
        b.tags = vec!["games".into()];
        let mut c = proj("o", "c");
        c.tags = vec!["Games".into()];
        let mut list = vec![a, b, c];
        // any case; only the keys given; projects without the tag do not count
        assert_eq!(remove_tag_from(&mut list, &["o/a".into(), "o/b".into()], "GAMES"), 2);
        assert_eq!(list[0].tags, vec!["Port".to_string()]);
        assert!(list[1].tags.is_empty());
        assert_eq!(list[2].tags, vec!["Games".to_string()]); // not selected: untouched
        assert_eq!(remove_tag_from(&mut list, &["o/a".into()], "Games"), 0);
    }
}

mod star_sync {
    use super::*;

    #[test]
    fn star_and_unstar_requests() {
        let net = MockNet::new(Err(GitHubError::not_found()));
        assert!(set_star(&net, "o", "r", "tok", true).is_ok());
        assert!(set_star(&net, "o", "r", "tok", false).is_ok());
        assert_eq!(*net.calls.borrow(), vec!["PUT /user/starred/o/r".to_string(), "DELETE /user/starred/o/r".into()]);
        // no token: nothing is sent
        assert!(matches!(set_star(&net, "o", "r", " ", true), Err(GitHubError::Other(m)) if m.contains("token")));
        assert_eq!(net.calls.borrow().len(), 2);
        // a read-only token: GitHub answers 403 (or 404), and the message says what to change
        net.send_status.set(403);
        assert!(matches!(set_star(&net, "o", "r", "tok", true), Err(GitHubError::Other(m)) if m.contains("Starring: Read and write")));
        net.send_status.set(404);
        assert!(matches!(set_star(&net, "o", "r", "tok", false), Err(GitHubError::Other(m)) if m.contains("Starring")));
        net.send_status.set(503);
        assert!(set_star(&net, "o", "r", "tok", true).is_err());
        // names that could leave the path are refused before anything is sent
        let before = net.calls.borrow().len();
        assert!(set_star(&net, "o", "../x", "tok", true).is_err());
        assert_eq!(net.calls.borrow().len(), before);
    }

    #[test]
    fn which_projects_are_starred_or_unstarred() {
        let mut synced = proj("s", "synced");
        synced.starred = true;
        let by_hand = proj("h", "hand");
        let mut other = proj("g", "lab");
        other.host = Some("gitlab.com".into());
        let list = vec![synced, by_hand, other];
        // backfill: only GitHub projects that Sync stars did not bring in
        assert_eq!(unstarred_github(&list), vec!["h/hand".to_string()]);
        // targets: GitHub ones among the keys, never another host
        let keys: Vec<String> = list.iter().map(project_key).collect();
        let t = github_targets(&list, &keys);
        assert_eq!(t.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), vec!["s/synced", "h/hand"]);
        assert_eq!((t[1].1.as_str(), t[1].2.as_str()), ("h", "hand"));
        assert_eq!(plural(1, "project"), "1 project");
        assert_eq!(plural(3, "project"), "3 projects");
    }

    #[test]
    fn two_way_setting_round_trip() {
        let d = parse_data(r#"{"settings": {"stars_two_way": true}, "projects": []}"#).unwrap();
        assert!(d.settings.stars_two_way);
        let text = serde_json::to_string(&d).unwrap();
        assert!(text.contains("\"stars_two_way\":true"));
        assert!(d.settings.extra.get("stars_two_way").is_none()); // known, not an unknown field
        let off = parse_data(r#"{"settings": {}, "projects": []}"#).unwrap();
        assert!(!off.settings.stars_two_way);
        assert!(!serde_json::to_string(&off).unwrap().contains("stars_two_way")); // off: not written
    }
}

#[test]
fn tabs_add_rename_delete_move() {
    let mut tabs: Vec<Tab> = Vec::new();
    let mut ps = vec![proj("a", "one"), proj("b", "two"), proj("c", "three")];
    assert_eq!(add_tab(&mut tabs, "  Games ").unwrap(), "Games");
    assert_eq!(add_tab(&mut tabs, "Tools").unwrap(), "Tools");
    assert_ne!(tabs[0].color, tabs[1].color); // new tabs get distinct colours
    assert!(add_tab(&mut tabs, "games").is_err()); // same name, any case
    assert!(add_tab(&mut tabs, "main").is_err()); // reserved for the built-in tab
    assert!(add_tab(&mut tabs, "all").is_err()); // its old name, still reserved
    assert!(add_tab(&mut tabs, " , ").is_err());

    let keys = vec![project_key(&ps[0]), project_key(&ps[1])];
    assert_eq!(move_to_tab(&mut ps, &tabs, &keys, "GAMES"), 2);
    assert_eq!(ps[0].tab.as_deref(), Some("Games")); // the tab's own spelling
    assert_eq!(move_to_tab(&mut ps, &tabs, &keys, "Games"), 0); // already there
    assert_eq!(move_to_tab(&mut ps, &tabs, &keys, "Nope"), 0); // unknown tab: nothing moves
    // a project moved into a tab leaves Main; the others stay there
    assert!(in_tab(&ps[0], "games") && !in_tab(&ps[0], "") && !in_tab(&ps[2], "Games") && in_tab(&ps[2], ""));
    assert_eq!(tab_keys(&ps, "Games").len(), 2);
    assert_eq!(tab_keys(&ps, ""), vec![project_key(&ps[2])]);
    ps[0].latest = Some(rel(2, "v2", "2026-01-01"));
    assert_eq!(tab_stats(&ps, &tabs), vec![(1, 0), (2, 1), (0, 0)]);
    // moving back to Main ("")
    let k1 = vec![project_key(&ps[1])];
    assert_eq!(move_to_tab(&mut ps, &tabs, &k1, ""), 1);
    assert!(in_tab(&ps[1], "") && !in_tab(&ps[1], "Games"));
    assert_eq!(move_to_tab(&mut ps, &tabs, &k1, "Games"), 1);

    assert!(rename_tab(&mut tabs, &mut ps, "games", "tools").is_err()); // would clash
    assert_eq!(rename_tab(&mut tabs, &mut ps, "games", "Play").unwrap(), "Play");
    assert_eq!(ps[1].tab.as_deref(), Some("Play"));
    assert!(shift_tab(&mut tabs, "Tools", -1));
    assert_eq!(tabs[0].name, "Tools");
    assert!(!shift_tab(&mut tabs, "Tools", -1));
    set_tab_color(&mut tabs, "play", 11);
    assert_eq!(tabs[1].color, 11);

    assert_eq!(delete_tab(&mut tabs, &mut ps, "Play"), 2);
    assert!(ps.iter().all(|p| p.tab.is_none())); // projects are kept, back in Main
    assert_eq!(tabs.len(), 1);
}

#[test]
fn tabs_saved_exported_and_imported() {
    let mut d = Data::default();
    d.projects = vec![proj("a", "one"), proj("b", "two")];
    add_tab(&mut d.settings.tabs, "Games").unwrap();
    set_tab_color(&mut d.settings.tabs, "Games", 4);
    let keys = vec![project_key(&d.projects[0])];
    move_to_tab(&mut d.projects, &d.settings.tabs, &keys, "Games");
    d.settings.tab = "Games".into();

    // saved and read back
    let back = parse_data(&data_to_json(&d)).unwrap();
    assert_eq!(back.settings.tabs, d.settings.tabs);
    assert_eq!(back.projects, d.projects);
    assert_eq!(back.settings.tab, "Games");
    // no tabs: nothing written
    assert!(!data_to_json(&Data::default()).contains("\"tabs\""));

    // a file naming a tab that is not in its list gets the tab; an unknown current tab falls back to Main
    let odd = parse_data(r#"{"settings": {"tab": "Gone"}, "projects": [{"owner": "o", "repo": "r", "tab": " Music "}]}"#).unwrap();
    assert_eq!(odd.settings.tabs.len(), 1);
    assert_eq!(odd.settings.tabs[0].name, "Music");
    assert_eq!(odd.projects[0].tab.as_deref(), Some("Music"));
    assert_eq!(odd.settings.tab, "");
    assert!(normalize_tabs(Some(&json!([{"name": "A", "color": 99}, {"name": "a"}, {"name": "All"}, {"name": "main"}, "junk"]))).len() == 1);

    // export carries the tabs and each project's tab; merging adds missing tabs and keeps mine
    let ex = build_export(&d.projects, &d.settings, "x");
    let incoming = parse_import_tabs(&ex);
    assert_eq!(incoming, d.settings.tabs);
    let mut mine = vec![Tab { name: "games".into(), color: 1, tags: Vec::new() }];
    assert_eq!(merge_tabs(&mut mine, &incoming), 0);
    assert_eq!(mine[0].color, 1);
    let mut theirs = parse_import(&ex).unwrap().0;
    assert_eq!(theirs[0].tab.as_deref(), Some("Games"));
    reconcile_tabs(&mut mine, &mut theirs);
    assert_eq!(theirs[0].tab.as_deref(), Some("games")); // follows my spelling
    // a whole projects.json works too
    assert_eq!(parse_import_tabs(&serde_json::from_str::<Value>(&data_to_json(&d)).unwrap()), d.settings.tabs);

    // merging duplicates keeps a tab
    let mut ps = vec![proj("x", "dup"), proj("x2", "dup")];
    ps[1].tab = Some("Games".into());
    let k: Vec<String> = ps.iter().map(project_key).collect();
    merge_duplicates_keeping(&mut ps, &k, Some("x/dup"));
    assert_eq!(ps[0].tab.as_deref(), Some("Games"));
}

#[test]
fn import_merge_and_replace_everything() {
    let mut src = Data::default();
    src.projects = vec![proj("a", "one"), proj("b", "two")];
    add_tab(&mut src.settings.tabs, "Games").unwrap();
    let k = vec![project_key(&src.projects[0])];
    move_to_tab(&mut src.projects, &src.settings.tabs, &k, "Games");
    src.projects[0].tags = vec!["fun".into()];
    set_tag_color(&mut src.settings.tag_colors, "fun", Some(3));
    src.settings.tag_rules = parse_rules_text("Emu: emulator").0;
    let raw = build_export(&src.projects, &src.settings, "x");

    // merge into a list that has one of the projects and a tab of its own
    let mut mine = Data::default();
    mine.projects = vec![proj("b", "two"), proj("z", "mine")];
    add_tab(&mut mine.settings.tabs, "Work").unwrap();
    let r = apply_import(&mut mine, &raw, parse_import(&raw).unwrap().0, false);
    assert_eq!((r.added, r.already, r.rules, r.tabs), (1, 1, 1, 1));
    assert_eq!(mine.projects.len(), 3);
    assert_eq!(mine.settings.tabs.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), vec!["Work", "Games"]);
    assert_eq!(mine.projects.iter().find(|p| p.repo == "one").unwrap().tab.as_deref(), Some("Games"));
    assert_eq!(mine.settings.tag_colors.get("fun"), Some(&3));
    assert_eq!(import_message(&r, false), "Imported: 1 new, 1 already in the list. 1 auto-tag rule added or extended. 1 tab added.");

    // replace
    let mut mine2 = Data::default();
    mine2.projects = vec![proj("z", "mine")];
    add_tab(&mut mine2.settings.tabs, "Work").unwrap();
    mine2.settings.tab = "Work".into();
    let r = apply_import(&mut mine2, &raw, parse_import(&raw).unwrap().0, true);
    assert_eq!(mine2.projects, src.projects);
    assert_eq!(mine2.settings.tabs, src.settings.tabs);
    assert_eq!(mine2.settings.tab, ""); // "Work" is gone: back to Main
    assert_eq!(import_message(&r, true), "Imported: list replaced with 2 projects. Auto-tag rules replaced (1). Tabs replaced (1).");

    // an old export (projects only) replaces the list but keeps my rules and tabs
    let mut mine3 = Data::default();
    add_tab(&mut mine3.settings.tabs, "Work").unwrap();
    let old = json!({"projects": [{"owner": "o", "repo": "r"}]});
    apply_import(&mut mine3, &old, parse_import(&old).unwrap().0, true);
    assert_eq!(mine3.settings.tabs.len(), 1);
}

#[test]
fn tab_colours_readable_with_white_text() {
    // WCAG contrast ratio against white
    fn lum(c: u32) -> f64 {
        let ch = |s: u32| {
            let v = ((c >> s) & 0xFF) as f64 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
    }
    let contrast = |c: u32| 1.05 / (lum(c) + 0.05);
    assert_eq!(TAB_COLORS.len(), TAG_COLOR_NAMES.len()); // one per colour name
    for (i, &c) in TAB_COLORS.iter().chain(std::iter::once(&MAIN_TAB_COLOR)).enumerate() {
        assert!(contrast(c) >= 4.5, "tab colour {} (#{:06X}) has contrast {:.2} with white", i, c, contrast(c));
    }
    assert_eq!(tab_rgb(12), TAB_COLORS[0]);
}

#[test]
fn manual_order_by_dragging() {
    let mut ps = vec![proj("o", "c"), proj("o", "a"), proj("o", "b")];
    // "manual" shows the list as stored
    assert_eq!(sort_order(&ps, "manual", true), vec![0, 1, 2]);
    // switching to manual keeps what was on screen (here: A-Z by name)
    adopt_order(&mut ps, "name", true);
    let names = |ps: &[Project]| ps.iter().map(|p| p.repo.clone()).collect::<Vec<_>>().join("");
    assert_eq!(names(&ps), "abc");
    // drag c before a, then a after b
    assert!(move_project(&mut ps, "o/c", "o/a", false));
    assert_eq!(names(&ps), "cab");
    assert!(move_project(&mut ps, "o/a", "o/b", true));
    assert_eq!(names(&ps), "cba");
    // dropping where it already is, on itself, or next to something unknown changes nothing
    assert!(!move_project(&mut ps, "o/b", "o/a", false));
    assert!(!move_project(&mut ps, "o/b", "o/b", true));
    assert!(!move_project(&mut ps, "o/b", "o/zzz", true));
    assert_eq!(names(&ps), "cba");
    // the order is saved and read back, and "manual" is a valid saved sort
    let mut d = Data::default();
    d.projects = ps.clone();
    d.settings.sort_col = "manual".into();
    let back = parse_data(&data_to_json(&d)).unwrap();
    assert_eq!(names(&back.projects), "cba");
    assert_eq!(back.settings.sort_col, "manual");
}

// ---------------------------------------------------------------------------
// 1.3.0: ETag cache, GraphQL batches, parallel checks, resume, tab rules, notes
// ---------------------------------------------------------------------------
#[test]
fn cache_kind_and_trimming() {
    assert_eq!(cache_kind("https://github.com/o/r/releases.atom"), Some(CacheKind::Feed));
    assert_eq!(cache_kind("https://api.github.com/repos/o/r/releases?per_page=10"), Some(CacheKind::Json));
    assert_eq!(cache_kind("https://api.github.com/repos/o/r/releases/latest"), Some(CacheKind::Json));
    assert_eq!(cache_kind("https://api.github.com/repos/o/r/tags?per_page=1"), Some(CacheKind::Json));
    assert_eq!(cache_kind("https://codeberg.org/api/v1/repos/o/r/releases?limit=10"), Some(CacheKind::Json));
    assert_eq!(cache_kind("https://api.github.com/repos/o/r/releases/tags/v1"), None); // notes
    assert_eq!(cache_kind("https://api.github.com/user/starred?per_page=100&page=1"), None);
    assert_eq!(cache_kind("https://api.github.com/repos/o/r"), None);
    // release notes, assets and authors are dropped; what the lookup reads stays
    let body = json!([{"id": 7, "tag_name": "v9", "name": "Nine", "body": "long notes", "assets": [{"name": "x"}], "author": {"login": "a"},
        "published_at": "2026-01-02T00:00:00Z", "html_url": "https://github.com/o/r/releases/tag/v9", "prerelease": true, "draft": false}]).to_string();
    let small: Value = serde_json::from_str(&compact_json(&body).unwrap()).unwrap();
    assert_eq!(small, json!([{"id": 7, "tag_name": "v9", "name": "Nine", "published_at": "2026-01-02T00:00:00Z", "html_url": "https://github.com/o/r/releases/tag/v9", "prerelease": true, "draft": false}]));
    let tags = json!([{"name": "v0", "commit": {"sha": "abc", "url": "u"}, "zipball_url": "z"}]).to_string();
    assert_eq!(serde_json::from_str::<Value>(&compact_json(&tags).unwrap()).unwrap(), json!([{"name": "v0", "commit": {"sha": "abc", "url": "u"}}]));
    let gitlab = json!([{"tag_name": "1.0", "description": "notes", "_links": {"self": "https://gitlab.com/g/p/-/releases/1.0", "edit_url": "e"}}]).to_string();
    assert_eq!(serde_json::from_str::<Value>(&compact_json(&gitlab).unwrap()).unwrap(), json!([{"tag_name": "1.0", "_links": {"self": "https://gitlab.com/g/p/-/releases/1.0"}}]));
    // the trimmed feed still parses to the same release
    let feed = format!("{}", FEED).replace("</title>\n    <author>", "</title><content type=\"html\">&lt;p&gt;big notes&lt;/p&gt;</content>\n    <author>");
    let small = compact_feed(&feed);
    assert!(!small.contains("big notes") && small.len() < feed.len());
    assert_eq!(parse_feed(&small, "o", "r"), parse_feed(FEED, "o", "r"));
    assert_eq!(parse_feed(&compact_feed("<feed></feed>"), "o", "r"), Ok(None));
}

#[test]
fn cache_answers_304_and_saves() {
    let c = HttpCache::new();
    let url = "https://api.github.com/repos/o/r/releases/latest";
    assert_eq!(c.etag(url), None);
    let (st, body) = c.finish(url, 200, Some("W/\"abc\""), json!({"id": 1, "tag_name": "v1", "body": "x"}).to_string());
    assert_eq!(st, 200);
    assert!(!body.contains("body"));
    assert_eq!(c.etag(url).as_deref(), Some("W/\"abc\""));
    // not modified: the remembered answer comes back as a 200
    let (st, again) = c.finish(url, 304, None, String::new());
    assert_eq!((st, again.as_str()), (200, body.as_str()));
    assert_eq!(c.take_hits(), 1);
    assert_eq!(c.take_hits(), 0);
    // URLs that are not release lookups pass through untouched and are never stored
    let other = "https://api.github.com/repos/o/r";
    assert_eq!(c.finish(other, 200, Some("e"), "{\"a\":1}".into()), (200, "{\"a\":1}".to_string()));
    assert_eq!(c.etag(other), None);
    // a 304 the cache cannot answer stays a 304 (the caller reports it)
    assert_eq!(c.finish("https://github.com/x/y/releases.atom", 304, None, String::new()).0, 304);
    // saved and read back
    let text = c.take_json_if_changed().unwrap();
    assert!(c.take_json_if_changed().is_none(), "nothing changed since");
    let back = HttpCache::from_json(&text);
    assert_eq!(back.etag(url).as_deref(), Some("W/\"abc\""));
    assert_eq!(back.finish(url, 304, None, String::new()).1, body);
    assert_eq!(HttpCache::from_json("junk").len(), 0);
    // an answer without an ETag forgets the old one
    c.finish(url, 200, None, json!({"id": 2}).to_string());
    assert_eq!(c.etag(url), None);
}

fn gql_node(name: &str, latest: Value, nodes: Value) -> Value {
    json!({"nameWithOwner": name, "latestRelease": latest, "releases": {"nodes": nodes}})
}

#[test]
fn graphql_picks_like_rest() {
    let stable = json!({"databaseId": 5, "tagName": "v1.0", "name": "One", "publishedAt": "2026-01-01T00:00:00Z", "url": "https://github.com/o/r/releases/tag/v1.0", "isPrerelease": false});
    let pre = json!({"databaseId": 9, "tagName": "v2.0-rc1", "name": "", "publishedAt": null, "createdAt": "2026-02-01T00:00:00Z", "url": "https://github.com/o/r/releases/tag/v2.0-rc1", "isPrerelease": true, "isDraft": false});
    let draft = json!({"databaseId": 11, "tagName": "v3", "isPrerelease": false, "isDraft": true});
    let n = gql_node("O/R", stable.clone(), json!([draft, pre.clone(), stable.clone()]));
    // stable only: latestRelease (same as /releases/latest)
    let r = graphql_pick(&n, "o", "r", false).unwrap();
    assert_eq!((r.id, r.tag.as_str(), r.source.as_str()), (Id::Int(5), "v1.0", "release"));
    // whatever is newest: the first release that is not a draft; createdAt when not published
    let r = graphql_pick(&n, "o", "r", true).unwrap();
    assert_eq!((r.tag.as_str(), r.prerelease, r.published_at.as_str()), ("v2.0-rc1", true, "2026-02-01T00:00:00Z"));
    // no stable release: the newest one (as REST falls back to the list)
    let n2 = gql_node("o/r", Value::Null, json!([pre]));
    assert_eq!(graphql_pick(&n2, "o", "r", false).unwrap().tag, "v2.0-rc1");
    // no release at all (REST would look at tags), renamed, or missing: left to REST
    assert!(graphql_pick(&gql_node("o/r", Value::Null, json!([])), "o", "r", true).is_none());
    assert!(graphql_pick(&gql_node("new/name", stable, json!([])), "o", "r", true).is_none());
    assert!(graphql_pick(&Value::Null, "o", "r", true).is_none());
    // the query names every repository with an alias, quoted safely
    let q = graphql_query(&[("o".into(), "r".into()), ("a-b".into(), "c.d".into())]);
    assert!(q.contains("r0:repository(owner:\"o\",name:\"r\")") && q.contains("r1:repository(owner:\"a-b\",name:\"c.d\")"));
}

/// A network for the threaded engine (MockNet uses RefCell, which is not Sync).
struct SyncNet {
    calls: std::sync::Mutex<Vec<String>>,
    graphql: Option<Value>,
    limit_after: Option<usize>,
}

impl Net for SyncNet {
    fn api_get(&self, path: &str, _t: &str) -> Result<Value, GitHubError> {
        let n = {
            let mut c = self.calls.lock().unwrap();
            c.push(path.to_string());
            c.len()
        };
        if self.limit_after.is_some_and(|l| n > l) {
            return Err(GitHubError::RateLimit("GitHub API rate limit reached.".into()));
        }
        let repo = path.split('/').nth(3).unwrap_or("x").to_string();
        Ok(json!([{"id": 1, "tag_name": format!("{}-v1", repo)}]))
    }
    fn feed_get(&self, _o: &str, _r: &str) -> Result<String, GitHubError> {
        Err(GitHubError::not_found())
    }
    fn http_json(&self, url: &str) -> Result<Value, GitHubError> {
        self.calls.lock().unwrap().push(url.to_string());
        Ok(json!([{"id": 3, "tag_name": "h1"}]))
    }
    fn rate_remaining(&self) -> Option<i64> {
        None
    }
    fn api_post(&self, path: &str, _t: &str, _b: &str) -> Result<Value, GitHubError> {
        self.calls.lock().unwrap().push(format!("POST {}", path));
        self.graphql.clone().ok_or(GitHubError::Other("no".into()))
    }
}

fn item(owner: &str, repo: &str, host: &str) -> CheckItem {
    CheckItem { key: format!("{}/{}", owner, repo), host: host.into(), kind: if host.is_empty() { None } else { Some("gitea".into()) }, owner: owner.into(), repo: repo.into(), include_pre: true }
}

#[test]
fn run_check_batches_then_parallel() {
    let items: Vec<CheckItem> = (0..7).map(|i| item("o", &format!("r{}", i), "")).chain([item("g", "h", "codeberg.org")]).collect();
    // GraphQL answers r0 and r1; r2 is renamed (left to REST); the rest are missing from the answer
    let rel = |t: &str| json!({"databaseId": 1, "tagName": t, "url": "https://github.com/o/x", "isPrerelease": false, "isDraft": false});
    let data = json!({"data": {"r0": gql_node("o/r0", Value::Null, json!([rel("a")])), "r1": gql_node("o/r1", Value::Null, json!([rel("b")])), "r2": gql_node("o/moved", Value::Null, json!([rel("c")]))}});
    let net = SyncNet { calls: Default::default(), graphql: Some(data), limit_after: None };
    let seen = std::sync::Mutex::new(Vec::new());
    let cancel = AtomicBool::new(false);
    let run = run_check(&net, &items, "token", 3, &cancel, &|k, _| seen.lock().unwrap().push(k.to_string()));
    assert_eq!((run.batched, run.batches), (2, 1));
    assert_eq!(run.results.len(), 8);
    assert!(run.unchecked.is_empty() && run.limit.is_none() && !run.stopped);
    assert_eq!(seen.lock().unwrap().len(), 8);
    let calls = net.calls.lock().unwrap().clone();
    assert_eq!(calls.iter().filter(|c| c.starts_with("POST")).count(), 1);
    assert!(!calls.iter().any(|c| c.contains("/r0/") || c.contains("/r1/")), "answered by GraphQL: {:?}", calls);
    assert!(calls.iter().any(|c| c.contains("codeberg.org")));
    let tag_of = |k: &str| run.results.iter().find(|(x, _)| x == k).and_then(|(_, r)| r.clone().ok().flatten()).map(|r| r.tag);
    assert_eq!(tag_of("o/r0").as_deref(), Some("a"));
    assert_eq!(tag_of("o/r2").as_deref(), Some("r2-v1"));
    // without a token there is no GraphQL at all
    let net = SyncNet { calls: Default::default(), graphql: None, limit_after: None };
    let run = run_check(&net, &items, "", 4, &cancel, &|_, _| {});
    assert_eq!((run.batched, run.results.len()), (0, 8));
    assert!(!net.calls.lock().unwrap().iter().any(|c| c.starts_with("POST")));
}

#[test]
fn run_check_stops_at_rate_limit_and_on_stop() {
    let items: Vec<CheckItem> = (0..10).map(|i| item("o", &format!("r{}", i), "")).collect();
    let net = SyncNet { calls: Default::default(), graphql: None, limit_after: Some(4) };
    let cancel = AtomicBool::new(false);
    let run = run_check(&net, &items, "", 1, &cancel, &|_, _| {});
    assert_eq!(run.limit.as_deref(), Some("GitHub API rate limit reached."));
    assert!(!run.stopped);
    assert_eq!(run.results.len(), 4);
    assert_eq!(run.unchecked, (4..10).map(|i| format!("o/r{}", i)).collect::<Vec<_>>());
    // Stop before anything ran
    let cancel = AtomicBool::new(true);
    let run = run_check(&net, &items, "", 2, &cancel, &|_, _| {});
    assert!(run.stopped && run.results.is_empty() && run.unchecked.len() == 10);
}

#[test]
fn resume_after_rate_limit() {
    let mut d = Data::default();
    for r in ["a", "b", "c"] {
        d.projects.push(normalize_project(&json!(format!("o/{}", r))).unwrap());
    }
    assert_eq!(resume_time(Some(1_000_600), 1_000_000), 1_000_630);
    assert_eq!(resume_time(None, 1_000_000), 1_003_600);
    assert_eq!(resume_time(Some(5), 1_000_000), 1_003_600); // in the past: an hour from now
    plan_resume(&mut d.settings, &["o/a".into(), "o/b".into()], 2000);
    plan_resume(&mut d.settings, &["o/b".into(), "o/c".into()], 2100);
    assert_eq!(d.settings.resume_keys, ["o/a", "o/b", "o/c"]);
    assert_eq!(d.settings.resume_at, 2100);
    // saved and read back
    let back = parse_data(&data_to_json(&d)).unwrap();
    assert_eq!((back.settings.resume_keys.clone(), back.settings.resume_at), (d.settings.resume_keys.clone(), 2100));
    // checked meanwhile: no longer waiting; not due yet: nothing
    resume_done(&mut d.settings, &["o/a".into()]);
    assert_eq!(take_resume(&mut d.settings, &d.projects, 2099), None);
    // one was removed from the list
    d.projects.retain(|p| p.repo != "c");
    assert_eq!(take_resume(&mut d.settings, &d.projects, 2100), Some(vec!["o/b".to_string()]));
    assert!(d.settings.resume_keys.is_empty() && d.settings.resume_at == 0);
    assert!(!data_to_json(&d).contains("resume"), "nothing written when nothing waits");
    resume_done(&mut d.settings, &["x".into()]);
    assert!(resume_message("GitHub API rate limit reached. Resets at 14:05.", 6, "14:06").contains("6 projects not checked yet; they will be checked automatically at 14:06."));
}

#[test]
fn tab_rules_move_tagged_projects() {
    let mut tabs = Vec::new();
    add_tab(&mut tabs, "Games").unwrap();
    add_tab(&mut tabs, "Tools").unwrap();
    assert_eq!(set_tab_tags(&mut tabs, "games", "Emulator, games ,"), Ok(vec!["Emulator".to_string(), "games".to_string()]));
    set_tab_tags(&mut tabs, "Tools", "cli").unwrap();
    assert!(set_tab_tags(&mut tabs, "nope", "x").is_err());
    assert_eq!(tab_rule_text(&tabs[0]), "Projects tagged Emulator or games move here");
    assert_eq!(tab_rule_text(&tabs[1]), "Projects tagged cli move here");
    let mut ps: Vec<Project> = ["o/a", "o/b", "o/c", "o/d"].iter().map(|s| normalize_project(&json!(s)).unwrap()).collect();
    ps[0].tags = vec!["GAMES".into()];
    ps[1].tags = vec!["cli".into(), "emulator".into()]; // the first tab in order wins
    ps[2].tags = vec!["cli".into()];
    ps[2].tab = Some("Games".into()); // put in a tab by hand: stays
    ps[3].tags = vec!["cli".into()];
    // only these keys
    assert_eq!(apply_tab_rules(&mut ps, &tabs, Some(&["o/a".to_string()])), 1);
    assert_eq!(ps[0].tab.as_deref(), Some("Games"));
    assert_eq!(ps[1].tab, None);
    assert_eq!(apply_tab_rules(&mut ps, &tabs, None), 2);
    assert_eq!((ps[1].tab.as_deref(), ps[2].tab.as_deref(), ps[3].tab.as_deref()), (Some("Games"), Some("Games"), Some("Tools")));
    // the rule travels with the tabs (saved, exported, merged)
    let mut d = Data::default();
    d.settings.tabs = tabs.clone();
    assert_eq!(parse_data(&data_to_json(&d)).unwrap().settings.tabs, tabs);
    let mut mine = vec![Tab { name: "games".into(), color: 3, tags: vec!["retro".into()] }];
    merge_tabs(&mut mine, &tabs);
    assert_eq!(mine[0].tags, ["Emulator", "games", "retro"]);
    assert_eq!(mine[0].color, 3);
    // import: an incoming project in Main with a rule tag lands in the tab
    let mut d = Data::default();
    d.settings.tabs = tabs;
    let raw = json!({"projects": [{"owner": "x", "repo": "y", "tags": ["Emulator"]}, {"owner": "x", "repo": "z"}]});
    let (incoming, _) = parse_import(&raw).unwrap();
    let r = apply_import(&mut d, &raw, incoming, false);
    assert_eq!(r.moved, 1);
    assert_eq!(d.projects[0].tab.as_deref(), Some("Games"));
    assert!(import_message(&r, false).contains("Tab rules moved 1 project into their tabs."));
    // the all-tabs view
    assert!(listed_in(&d.projects[0], "", true, true) && !listed_in(&d.projects[0], "", true, false) && !listed_in(&d.projects[0], "", false, true));
    assert_eq!((tab_name_of(&d.projects[0]), tab_name_of(&d.projects[1])), ("Games", "Main"));
}

#[test]
fn new_settings_round_trip() {
    let mut d = Data::default();
    assert!(!data_to_json(&d).contains("check_every"));
    d.settings.search_all_tabs = true;
    d.settings.check_every = 6;
    d.settings.tray = true;
    let back = parse_data(&data_to_json(&d)).unwrap();
    assert!(back.settings.search_all_tabs && back.settings.tray);
    assert_eq!(back.settings.check_every, 6);
    assert_eq!(parse_data(r#"{"settings": {"check_every": 99999, "resume_at": 5}}"#).unwrap().settings.check_every, 168);
    assert_eq!(parse_data(r#"{"settings": {"resume_at": 5}}"#).unwrap().settings.resume_at, 0, "no keys, no wait");
}

#[test]
fn schedule_times() {
    assert_eq!(iso_seconds("1970-01-02T00:00:00"), Some(86400));
    assert_eq!(iso_seconds("2026-12-06T10:30:15").unwrap() - iso_seconds("2026-12-05T10:30:15").unwrap(), 86400);
    assert_eq!(iso_seconds("2024-03-01T00:00").unwrap() - iso_seconds("2024-02-28T00:00").unwrap(), 2 * 86400); // leap year
    assert_eq!(iso_seconds("junk"), None);
    assert!(!auto_check_due("2026-12-06T10:00:00", "2026-12-06T12:00:00", 0));
    assert!(!auto_check_due("2026-12-06T10:00:00", "2026-12-06T12:59:59", 3));
    assert!(auto_check_due("2026-12-06T10:00:00", "2026-12-06T13:00:00", 3));
    assert!(auto_check_due("", "2026-12-06T13:00:00", 3));
    assert!(auto_check_due("2026-12-07T10:00:00", "2026-12-06T13:00:00", 3), "clock went back");
    assert_eq!(interval_text(0), "Off");
    assert_eq!(interval_text(6), "Every 6 hours");
    assert_eq!(interval_text(24), "Once a day");
}

#[test]
fn daily_check_times() {
    assert_eq!(parse_check_times("19:30, 7:00;7:00 ").unwrap(), vec!["07:00", "19:30"]);
    assert_eq!(parse_check_times("").unwrap(), Vec::<String>::new());
    assert!(parse_check_times("7am").is_err());
    assert!(parse_check_times("24:00").is_err());
    assert!(parse_check_times("07:60").is_err());
    assert!(parse_check_times("007:00").is_err());
    let t = vec!["07:00".to_string()];
    // before 7: not yet; after 7 with the last check yesterday: due; once checked: not again today
    assert!(!daily_check_due(&t, "2026-12-08T07:00:05", "", "2026-12-09T06:59:59"));
    assert!(daily_check_due(&t, "2026-12-08T07:00:05", "", "2026-12-09T07:00:00"));
    assert!(daily_check_due(&t, "", "", "2026-12-09T15:00:00"), "server started late: catches up");
    assert!(!daily_check_due(&t, "2026-12-09T07:00:10", "", "2026-12-09T07:30:00"));
    // a failed attempt (rate limit: no last_sync) is not retried every 30 seconds
    assert!(!daily_check_due(&t, "2026-12-08T07:00:05", "2026-12-09T07:00:01", "2026-12-09T07:30:00"));
    // a manual check at 06:00 does not count for 07:00
    assert!(daily_check_due(&t, "2026-12-09T06:00:00", "", "2026-12-09T07:00:30"));
    let two = vec!["07:00".to_string(), "19:00".to_string()];
    assert!(daily_check_due(&two, "2026-12-09T07:00:10", "", "2026-12-09T19:00:01"));
    assert!(!daily_check_due(&[], "", "", "2026-12-09T19:00:01"));
    // stored and read back; junk dropped
    let mut d = Data::default();
    d.settings.check_at = t.clone();
    let back = parse_data(&data_to_json(&d)).unwrap();
    assert_eq!(back.settings.check_at, t);
    let junk = parse_data(r#"{"projects":[],"settings":{"check_at":["nope"]}}"#).unwrap();
    assert!(junk.settings.check_at.is_empty());
}

#[test]
fn notes_as_plain_text() {
    let md = "## What's new\r\n\r\n* **Faster** checks (`GraphQL`)\r\n- [Docs](https://x.y/z) updated\n  + nested\n\n\n\n![shot](https://x/y.png)\n<!-- hidden -->\n<details><summary>More</summary>\n\nHidden &amp; shown\n</details>\n---\n```\ncode line\n```\n> quoted\na < b";
    let t = notes_text(md);
    assert_eq!(t, "What's new\n\n\u{2022} Faster checks (GraphQL)\n\u{2022} Docs updated\n  \u{2022} nested\n\nMore\n\nHidden & shown\n\n    code line\n\u{2502} quoted\na < b");
    let n = ReleaseNotes { title: "v1".into(), tag: "v1".into(), published: "2026-12-01".into(), url: "u".into(), text: "".into(), assets: vec![("app.exe".into(), 3 * 1024 * 1024 + 1), ("src.zip".into(), 0)] };
    assert_eq!(n.display(), "Published 2026-12-01\n\nThis release has no notes.\n\nDownloads:\n\u{2022} app.exe (3.0 MB)\n\u{2022} src.zip");
    assert_eq!(size_text(2048), "2 KB");
    assert_eq!(size_text(10), "10 bytes");
}

#[test]
fn notes_fetch_per_host() {
    let mut p = normalize_project(&json!({"owner": "o", "repo": "r", "latest": {"id": 1, "tag": "v1/x", "url": "https://github.com/o/r/releases/tag/v1"}})).unwrap();
    let net = MockNet::new(Err(GitHubError::not_found())).on("/repos/o/r/releases/tags/v1%2Fx", Ok(json!({"name": "Big one", "body": "**hi**", "published_at": "2026-11-30T00:00:00Z", "html_url": "https://github.com/o/r/releases/tag/v1", "assets": [{"name": "a.apk", "size": 2048}]})));
    let n = fetch_release_notes(&net, &p, "").unwrap();
    assert_eq!((n.title.as_str(), n.text.as_str(), n.published.as_str(), n.assets.clone()), ("Big one", "hi", "2026-11-30", vec![("a.apk".to_string(), 2048)]));
    // rate-limited: the feed's copy of the notes
    let feed = r#"<feed><entry><id>x</id><link rel="alternate" href="https://github.com/o/r/releases/tag/v1%2Fx"/><title>From feed</title><updated>2026-11-29T00:00:00Z</updated><content type="html">&lt;p&gt;Fixed &amp;amp; faster&lt;/p&gt;</content></entry></feed>"#;
    let net = MockNet::new(Ok(feed.into())).on("/repos/o/r/releases/tags/", Err(GitHubError::RateLimit("limit".into())));
    let n = fetch_release_notes(&net, &p, "").unwrap();
    assert_eq!((n.title.as_str(), n.text.as_str()), ("From feed", "Fixed & faster"));
    // a git tag has no notes; no release at all is an error
    p.latest.as_mut().unwrap().source = "tag".into();
    assert!(fetch_release_notes(&net, &p, "").unwrap().text.contains("git tag"));
    p.latest = None;
    assert!(matches!(fetch_release_notes(&net, &p, ""), Err(GitHubError::NoReleases(_))));
    // GitLab: description and asset links
    let g = normalize_project(&json!({"owner": "grp", "repo": "proj", "host": "gitlab.com", "kind": "gitlab", "latest": {"id": "1.0", "tag": "1.0"}})).unwrap();
    let net = MockNet::new(Err(GitHubError::not_found())).url("https://gitlab.com/api/v4/projects/grp%2Fproj/releases/1.0", Ok(json!({"name": "", "description": "# Notes", "released_at": "2026-10-01T00:00:00Z", "assets": {"links": [{"name": "bin.tar.gz"}]}})));
    let n = fetch_release_notes(&net, &g, "").unwrap();
    assert_eq!((n.title.as_str(), n.text.as_str(), n.assets.len()), ("1.0", "Notes", 1));
}

#[test]
fn search_for_projects_without_tags() {
    let mut a = proj("o", "alpha");
    a.tags = vec!["Games".into()];
    let ps = vec![a, proj("o", "beta"), proj("o", "gamma")];
    assert_eq!(filter_matches_with(&ps, "no:tags", "all", false, &[]), vec![false, true, true]);
    assert_eq!(filter_matches_with(&ps, "NO:TAGS beta", "all", false, &[]), vec![false, true, false]);
    assert_eq!(filter_matches_with(&ps, "no:tags", "all", true, &[]), vec![false, true, true]);
    assert_eq!(filter_matches_with(&ps, "", "untagged", false, &[]), vec![false, true, true]);
}
