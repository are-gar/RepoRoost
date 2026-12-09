# Changelog

## [Server 0.3.0] - 2026-12-09

- **Check daily at** (Settings): check every project at one or more times of day, such as `07:00` or `07:00, 19:30` (24-hour, the server's time zone, `TZ`). A server that was off at that time checks once when it is back the same day; a daily check cut short by the rate limit is not retried until the next time (the projects it missed are checked when the limit resets). Stored as `check_at` in `projects.json`.
- **All projects**: a sidebar row under New releases, and a *Main | All projects* switch above the list (on phones too), list every project from every tab, each with its tab named. It is a filter: the tab shown and the tabs themselves do not change, and a project added while it is shown goes to Main (as from New releases). Check for updates there checks everything.
- **Drag and drop**: every row has a handle (⋮⋮). Drag it between rows to rearrange the list (it switches to *My order*), or onto a tab in the sidebar to move the project there. On a phone a bar of tabs appears at the top while dragging. Works with a mouse, a pen or a finger; Esc cancels.
- **Auto-tag rules editor** (Settings > *Tag rules ...*), with *Also tag every project that matches now*. Until now rules could only be edited in the Windows app.
- Fixed: **Remove did nothing** (nor did *Delete tab*, *Mark all as seen* and *Import*). Their confirmation dialogs threw an error on the confirming button, so the action never ran. The dialog code expected every dialog to return a value; the plain confirmation ones do not.
- The status filter's first choice is called *Any status* (it was *All projects*, which now means every tab).

## [Android 1.7.0] - 2026-12-09

- **Welcome page** on the first start: *Sync with my RepoRoost server* (opens the server sign-in; *Back* returns to the welcome) or *Use the app on its own* (a list on the phone). Shown only on a fresh install, so updating with a list of your own, or already connected to a server, skips it. Laid out in two columns when held sideways, and works with a controller. Either choice can be changed later in Settings > Server.
- **All projects** on the tab band, right after New releases (and in the sidebar when held sideways): every project from every tab, each naming its tab. It is a filter: your tabs do not change, and a project added while it is shown goes to Main. Check for updates, pull to refresh and X on a controller check everything there. L1 / R1 include it.
- **Add to Obtainium** is now a full-width marigold button right under *Mark as seen / Release / Repo* in the details sheet (before, it sat at the end of a row you had to scroll sideways), and it is in the hold-A menu for controllers. As before it shows only when Obtainium is installed.
- In server mode both work against the server (needs server 0.3.0 for adding to Main from All projects; older servers list All projects but add to the tab shown).
- The status filter's first choice is called *Any status*.

## Windows discontinued - 2026-12-09

RepoRoost continues as the Docker server and the Android app only. The Windows app (`src/`, `build.bat`, its CI job and screenshots) was removed from the repository; Windows 1.5.0 stays available on the Releases page, and its source in the Git history (tag v1.5.0). To move a list: Export in the Windows app, Import on the server or in the Android app. Features that only the Windows app had: star sync (one- and two-way), the duplicates view and merging, picking tag colours, renaming or deleting a tag everywhere (Tag settings), the tray icon. The core library keeps their logic.

## [Android 1.6.0] - 2026-12-08

Android only; Windows stays at 1.5.0. Needs a RepoRoost server 0.2.0 or newer for server mode.

- **Server mode** (Settings > Server...): use the list of a RepoRoost server (the Docker web version) instead of the list on the phone. Sign in once with the server's password; the app keeps the server's session (not the password). Every change you make goes to the server, Check for updates and Check now ask the server to check and follow its progress, and Stop stops it. The token field is hidden: the server uses its own.
- **Notifications in server mode**: "Notify about new releases" asks the server now and then and notifies about releases it has not notified before (the first time after connecting only remembers what is waiting).
- The list on the phone is kept while connected and comes back when you disconnect. When the server cannot be reached (away from home without the VPN) the last list stays on screen with a message; a session the server no longer knows asks you to connect again.
- In server mode the app never checks by itself (no check on launch, no resume job): the server does that on its own schedule.

## [Server 0.2.0] - 2026-12-08

- For the Android app: `POST /api/login` (JSON, answers a session id the app sends as `Authorization: Bearer`), `POST /api/logout`, and the operations `export`, `reorder` (drag to rearrange) and `check` with `keys` (Check now on one project). `view` also says whether Search all tabs is on.
- Sessions in use renew themselves once less than half of their 30 days is left, so a browser or phone used now and then stays signed in.

## [Server 0.1.0] - 2026-12-08

New: **RepoRoost server**, a self-hosted web version for Docker (`server/`, crate `reporoost-server`). Windows and Android are unchanged.

- Browser UI for PC and phone in the navy and marigold look: New releases, tabs (add, rename, colour, order, tab rules, delete), tag chips and No tags, search, filters, sorting, details panel (Mark as seen, release page, repository, release notes, tags, rename, favourite, move to tab, remove), Import (merge / replace) and Export, settings, light / dark theme.
- Checks run on the server with the core's engine (GraphQL batches with a token, parallel requests, ETag cache, resume after the rate limit), also on a schedule and at start.
- One password login (secret file, at least 8 characters; 30-day HttpOnly SameSite=Strict sessions; a minute's lock after five wrong passwords). The GitHub token is read from its own secret file and never reaches the browser, `projects.json` or an export.
- Same `projects.json` format as the other apps; image runs as UID 1000 with a read-only filesystem. See server/README.md.

## [Android 1.5.0] - 2026-12-07

Android only; Windows stays at 1.5.0.

### Landscape and handhelds (Retroid Pocket, AYN Odin)
- **Landscape layout**: on a screen held sideways (at least 480 dp wide) the tabs move into a navy sidebar on the left, like the Windows app: the rooster with *Add*, *Check for updates* and the menu at the top, then *New releases*, the tabs and *+ New tab*, and the status line at the bottom (six lines at most; tap it for the whole text). The app bar is hidden and the tags sit at the end of the owner/repo line, so the list keeps the height. Turning the screen switches layouts on the spot and keeps the search, the scroll position, a running check and an open project.
- **Details sheet in landscape** comes in from the right edge at full height and scrolls as a whole, with the actions above the release notes. Before, it was taller than the screen and its lower buttons could not be reached.
- **Controller and D-pad**: every pill and button can be reached and shows a marigold (dark) or magenta (light) outline when selected; A opens, B goes back. L1 / R1 = previous / next tab (New releases included), X = check for updates (or stop), Y = search, Start = menu. Holding A on a project opens *Details*, *Move up*, *Move down* and *Move to tab* (dragging needs a finger).

### Obtainium
- When Obtainium (which installs and updates Android apps from their releases) is on the phone, a project's details sheet has **Add to Obtainium**: it opens Obtainium's *Add app* screen with the repository filled in, or that app's page if Obtainium already tracks it. Without Obtainium the button is not shown.

## [1.5.0] - 2026-12-06

Windows 1.5.0 and Android 1.4.0.

### Finding projects without tags
- Type `no:tags` in the search box to list the projects that have no tags (Windows and Android; it combines with other words, and works in the Windows tags-only search too). The search boxes' hint says so.
- Windows: a **No tags** chip leads the tags in the sidebar.

### Sidebar tags (Windows)
- The tag chips have their tag colours, like the pills in the list; the one shown gets a white outline.
- Right-click a tag chip: *Show only "tag"*, *Color* and *Tag settings...*.
- A tag (or *No tags*) picked in the sidebar or the *Show* menu now lists its projects from every tab, matching the counts on the chips; the header names the tag.

### Search box (Windows)
- A click anywhere outside the search box (sidebar, header, details panel, empty space) or Enter leaves it; before, only *Clear* did.

## [1.4.1] - 2026-12-06

### Fixed
- Windows: moving the mouse over the sidebar no longer makes it flicker. The window now draws off-screen and copies the result in one go, and hovering repaints only the two rows that change.

## [1.4.0] - 2026-12-06

### New look (Windows)
- **Sidebar** in deep navy: *New releases* (every project with an update, from every tab, with the total), the tabs as rows with their update counts (right-click one for its menu, as before), the tags as chips (click to filter), the last check and API calls left, and *Sync stars*, *Import*, *Export*, *Settings* and the theme switch. The toolbar and the tab strip are gone.
- **Header** above the list: the tab's name, how many projects it holds and how many have a new release, the *Add a project* box and *Check for updates*.
- **Details panel** on the right for the selected project: avatar, description, the new release (old -> new), *Mark as seen*, *Release page*, *Repository*, the release notes (read on selection with a token, or with *Load release notes*), tags, last check, favourite, *Edit tags* and *Remove*. It steps aside when the window is too narrow; Source and Last checked are only listed as columns then.
- **List**: an avatar with each project's initials, the new version in a magenta badge, rows with an update tinted sky blue with a marigold stripe, the selected row outlined. Colours: deep navy, marigold and magenta, in light and dark mode.
- The update highlight has a new default, **Sky** (Settings still offers the others; Green is now a choice of its own). Android gets Sky as its default too.

### New icon
- RepoRoost has a new icon: a low-poly white rooster in black glasses on sunflower yellow, with a speech bubble holding a bell. It replaces the hen in the exe, the window, the notification area and `docs/icon.png`.

## [Android 1.3.0] - 2026-12-06

### New look (Android)
- The same colours as Windows: a deep navy top bar and tab band, marigold for the tab shown and the update counts, magenta for new versions, in Light, Dark and Black (OLED).
- **New releases** leads the tab row: every project with an update, from every tab (each row says which tab it is in).
- Rows get an initials avatar, the release as *old -> new* with the new version in a badge, and the Sky highlight with a marigold stripe.
- **Tap a project** for a details sheet from the bottom (instead of the old menu): description, new release, *Mark as seen* (or *Check now*), *Release*, *Repo*, the release notes (read at once with a token, else with *Load release notes*), its tags, and *Tags*, *Move to tab*, *Rename*, *Favorite*, *Check now* and *Remove*. Swipe it down or tap outside to close it. Long-press still drags.
- Drag-and-drop and pull-to-refresh use the new colours too.

### New icon
- The rooster as an adaptive launcher icon (yellow background, rooster foreground), so it fits any launcher shape.
- The default update highlight is now **Sky** (Green is still in Settings).

## [1.3.0] - 2026-12-06

### Faster checks, lighter on the rate limit
- **GraphQL batches:** with a token, GitHub projects are asked for 50 at a time through GitHub's GraphQL API. A list of 500 takes about ten requests. Anything GraphQL can't answer the way the usual lookup would (renamed or missing repositories, tags without releases) is checked the usual way, so the results are the same either way.
- **Several at once:** everything else is checked by six requests at a time instead of one after another.
- **Conditional requests:** every release lookup is remembered with its ETag (in `reporoost-cache.json` next to `projects.json`, trimmed to the fields the lookup reads). The next check sends the ETag back; GitHub answers *304 Not Modified* without counting it against the rate limit. The status bar says how many answers were unchanged and how many came through GraphQL.
- **Resume after the rate limit:** a check that hits the limit remembers the projects it did not reach and checks them automatically when the limit resets (also after a restart). New settings fields: `resume_keys`, `resume_at`.

### Running in the background
- Settings > **Check every project for updates while running** (Off, every hour, 3, 6 or 12 hours, once a day) and **Keep running in the notification area when closed**. With the second, closing or minimizing hides the window; the notification-area icon brings it back (click) or offers *Check all projects* and *Exit* (right click).
- New releases found by a scheduled check or a resume, or while the window is hidden, are announced with a notification; clicking it shows the updates. New settings fields: `check_every`, `tray`.

### Tabs
- **Tab rules:** right-click a tab > *Tab rule...*: projects in Main that get one of the rule's tags (Edit tags, auto-tag rules, adding, star sync, import) move into that tab. Saving a rule applies it to Main right away. Projects put in a tab by hand stay there. The rule is stored with the tab (`"tags"`), exported and merged with it.
- **Show > Search all tabs:** a search or Show filter looks in every tab; the Repository column names the tab of projects from other tabs, and *Possible duplicates* pairs projects across tabs. Remembered (`search_all_tabs`).
- The tab *Color* menu shows a swatch for each colour.

### Also
- **Release notes:** right-click a project > *Release notes...* shows the current release's notes as plain text (Markdown and HTML cleaned up), with its downloads and sizes. Read on demand; when the API is rate-limited the release feed supplies them.
- With *Sync stars and check on launch* off, the status line now says what is in the list instead of "Add a project to get started."
- The token note in Settings explains what a token adds (GraphQL, the higher limit).
- Code: `core/src/check.rs`, `cache.rs` and `notes.rs` (shared with Android, 11 new tests, 95 in all); `src/ui.rs` split into `ui/jobs.rs`, `ui/tray.rs`, `ui/draw.rs` and `ui/files.rs`.
- CI (`.github/workflows/ci.yml`) runs the core tests and builds the Windows exe and the Android APK on every push and pull request.
- Test helpers committed: `tools/win-test.ps1` with `tools/Shot.cs` (window messages and PrintWindow only), and `tools/android-test.sh` (adb).

## [Android 1.2.0] - 2026-12-06

- **Faster checks:** with a token, GitHub projects are checked 50 at a time through GraphQL; the rest four at a time; every lookup sends the ETag of the last answer (unchanged answers cost no rate limit).
- **Resume after the rate limit:** the projects a check could not reach are checked by a one-off background job once the limit resets; the status line says when.
- **Release notes** in each project's menu.
- **Tab rules** (long-press a tab > *Tab rule...*) and **Search all tabs** (menu), as on Windows; rows from another tab say which tab they are in.
- Code: the Settings, Sort, About, Release notes and Tab rule dialogs moved to `Dialogs.java`, drag-and-drop drawing to `DragViews.java`.

## [1.2.0] - 2026-12-05

### Main tab
- The built-in **All** tab is now **Main**. New projects go into Main (or into the tab shown when you add them), and a project moved into one of your tabs **leaves Main**: every project is in exactly one tab. *Move to tab > Main* puts it back; deleting a tab sends its projects back to Main.
- *Check for updates* on Main checks the projects in Main. With no tabs of your own that is every project, as before. Right-click Main > **Check all projects (every tab)** checks everything; that and the check on launch count as a sync.
- "Main" and "All" are reserved tab names. The file format is unchanged: projects without a `"tab"` are the ones in Main.
- After a check, the status bar counts the updates among the projects that were checked (not the whole list), and mentions possible duplicates only after a check of every project.
- README screenshots retaken with the Main tab.

## [Android 1.1.0] - 2026-12-05

- **Pull down to refresh**: with the list at its top, drag it down until the spinner fills and let go to check the tab shown for updates.
- The **Main** tab, as in Windows 1.2.0: it holds the projects that are in none of your tabs; dropping a project on Main moves it back there. Long-press Main for *Check this tab* or *Check all projects (every tab)*. The check on launch and background checks still check every project.

## [1.1.0] - 2026-12-05

🐣 **Tabs, and RepoRoost for Android.** Windows 1.1.0 and the first Android release (Android 1.0.0, see below) read and write the same `projects.json` / export format. The file format number (`"min_version"`) stays `2.6.0`: the new fields are ones older versions keep untouched when they save.

### Tabs
- Group projects into your own **tabs**, shown as a strip of coloured pills between the filter row and the list. **All** always shows every project; each of your tabs shows the projects moved into it. A project is in at most one tab.
- **Check for updates checks the tab you're on** (on *All*: everything; only a full check counts as a sync). Each tab shows its number of updates (`Games · 3`).
- Click a tab to show it; **Ctrl+Tab** / **Ctrl+Shift+Tab** cycle through them. Right-click a tab: *Check this tab*, *Rename...*, *Color* (12 colours), *Move left / right*, *Delete tab...* (its projects stay under All), *New tab...*. The "+" pill adds a tab.
- Move projects with right-click > **Move to tab** (or *No tab (only in All)*, or *New tab...*). Projects added while a tab is shown go into that tab. *Merge duplicates* keeps a tab.
- Tabs are filled with their colour and white text; every tab colour has at least 4.5:1 contrast with white (checked by a test). The tab shown gets a ring and bold text.
- New fields: `"tabs"` and `"tab"` (the tab shown) in `settings`, `"tab"` on a project.

### Import and export
- Exports now carry the **auto-tag rules** and the **tabs** (with each project's tab), next to the projects, tags and tag colours. Older versions read such a file and ignore the extras.
- Import says how many rules and tabs a file has. **Merge** adds rules you lack (a rule for the same tags gets the words it lacks) and tabs you lack; **Replace** uses the file's rules and tabs (a file without any leaves yours alone).
- Merge and Replace now behave the same in the Windows and Android apps (one shared implementation).

### Also
- New sort `"manual"` (*My order*, set by dragging on Android): the list's own order. The Windows app shows it when the file uses it.
- The platform-neutral logic moved to its own crate, `core/` (`reporoost-core`), which the Windows and Android apps share. `cargo test -p reporoost-core` runs the tests.

## [Android 1.0.0] - 2026-12-05

📱 **First release of RepoRoost for Android** (Android 8.0 and newer), built on the same core as the Windows app. `RepoRoost-Android-1.0.0.apk`.

- The list with update highlights, tag pills, search, the status filter, tag filters and sorting. Tap a project for its menu: open the release page or repository, mark as seen, check now, move to tab, edit tags, rename, favorite, remove.
- **Tabs** as a scrollable row of coloured pills: tap to show, swipe the list sideways for the next one, long-press for the tab menu.
- **Tap and hold a project to drag it**: a line shows where it will land between two others (the list then uses *My order*), or drop it on a tab to move it there (*All*: out of its tab; *+*: a new tab).
- Add projects from GitHub, GitLab, Codeberg, Gitea and Forgejo, or **share a link** to RepoRoost from the browser.
- **Background checks** (every hour to once a day) with a notification for new releases; checking on launch can be turned off.
- **Import / Export** in the Windows app's format (Merge or Replace), through Android's file picker.
- Settings: optional GitHub token (kept in the app's private storage, never exported), **Theme** (Follow the system, Light, Dark, Black (OLED)), update highlight colour, topics as tags.
- HTTPS goes through Android's own network stack, so the phone's certificates and proxy settings apply.

## [1.0.0] - 2026-12-04

🐔 **First release as RepoRoost.** RepoRoost starts its own version numbers at 1.0. It contains everything listed below, from GitHub Release Tracker 2.6.0 and earlier. The data file's `"min_version"` is a file format number that stays on the old numbering (`2.6.0`), so RepoRoost 1.0 opens and saves files from the 2.6 builds, and they open its files.

### Renamed to RepoRoost
- The app is now called **RepoRoost**, with a new icon: a round, big-eyed white hen holding a tag, with the orange "new release" dot. Window title, About window, exe details, message boxes, the built exe (`RepoRoost.exe`), the User-Agent sent to servers, and exported file names (`reporoost_YYYY-MM-DD.json`) use the new name.
- About window: describes what RepoRoost does (and keeps the credit to GitHub Release Tracker), with a link to github.com/are-gar/RepoRoost.
- README: new header with the icon, a screenshot tour of the features (demo data), and the full-size icon in `docs/icon.png` (1024 px).
- Unchanged on purpose, so nothing is lost on upgrade: `projects.json` (same format, same place next to the exe), the `%APPDATA%\GitHubReleaseTracker` fallback folder, the key the token is encrypted with, and the Windows app ID (taskbar pins keep working).

### Two-way GitHub stars
- Settings > **GitHub stars**: *Read only* (the default; stars are only read by Sync stars) or **Two-way sync**: adding a GitHub project stars it on the token owner's account, and removing GitHub projects unstars them. The Remove question says how many will be unstarred. Starring and unstarring run in the background with the progress bar and Stop; failures are named in the status bar and the project stays removed.
- **Star hand-added projects...** (Settings): stars the GitHub projects that were added by hand (not by Sync stars), after asking. Starred projects then count as synced stars, so unstarring one on GitHub makes the next Sync stars offer to remove it.
- Needs a token with *Starring: Read and write*; Save says so if two-way is picked without a token. A note under the setting explains both modes and the token each needs (Read only: optional, read-only; Starring: Read-only to sync your own stars with a blank username). Projects on other hosts are skipped; *Merge duplicates* never unstars.
- New setting `"stars_two_way"`. The app's first write requests: `PUT` / `DELETE https://api.github.com/user/starred/<owner>/<repo>`, sent only in these cases.

### Safer tag menus
- Right-clicking a tag pill no longer offers *Delete tag from all projects* or *Rename tag*. It offers **Remove "tag" from this project** instead (from every selected project when the row is part of a selection), which acts at once.
- The row menu's *Delete tag* (which deleted the tag everywhere) and *Rename tag* are replaced by **Remove tag** > the tags of the selected projects, taken off those projects only.
- New **Tag settings** window (Settings > *Tag settings...*, or *Tag settings...* in the pill and row menus): every tag in use with its project count, **Rename for all projects...** and **Delete from all projects...** (asks first; *No* is the default). Double-click a tag to rename it.
- Settings: the *Tag rules...* and *Tag settings...* buttons share a "Tags" row.

### Progress
- While *Check for updates* or *Sync stars* runs, the bottom bar shows a **progress bar** and live status: `Checking 124 of 515 (23%) · owner/repo · 3 updates, 1 error so far`, or the pages of stars read so far (a moving bar, as the number of stars is not known in advance).
- **Stop** button next to the bar. A stopped check keeps the results it already has and says how many projects were not checked (it does not count as a sync). A stopped star sync changes nothing.
- The **taskbar button** shows the same progress.
- Rows the check has not reached yet read **Checking...** in the Status column. Projects are checked in the order the list shows them.

---

*The entries below are from before the rename, numbered as GitHub Release Tracker.*

## [2.6.0] - 2026-12-04

### Token
- The GitHub token is now stored **encrypted for your Windows account** (Windows DPAPI, with an app-specific key) as `"token_protected"` in `projects.json`, never in plain text. A plain-text token from an older version is read once and encrypted when the app starts. On another Windows account or PC the token cannot be decrypted: the app says so once, works without it, and keeps the encrypted token in the file until you enter a new one in Settings. The Settings note says how it is stored.

### Safer saving
- Fields the app does not know (from a newer version) are kept as they are when it saves: per project, in `"settings"` and at the top level (at most 50 per object, 32 KB).
- `projects.json` now carries `"min_version"` (the oldest version that may save it). A version older than that opens the file **read-only** (the title says so) and saves nothing. Versions before 2.6.0 know neither rule.

### Duplicates and renames
- *Show:* > **Possible duplicates** lists projects that look like the same thing, group by group: the same repository name under different owners, the same description (30+ characters), or a release link pointing at another listed project.
- Right-click > **Merge duplicates...** (two or more selected) keeps one project and removes the others. The kept one is the working one with the newest release (on a tie, the one the others' links point at), or the row you right-clicked if you pick that. It gets every tag of the group, the favorite star if any had it, a custom name, and counts as added by hand if any was.
- Right-click > **Not duplicates** stops listing the selected projects together (saved as `"dup_ignored"` pairs).
- **Renamed or moved GitHub repositories** are followed: when a project's release link points at another owner/repo, the update check moves the project to the new address (unless that address is already listed). The status bar names the moved projects and how many duplicate groups there are.

### Auto-tag rules
- Settings > **Tag rules...**: one rule per line, `Tags: words`. Projects whose name, repository, description or topics contain one of the words get the tags. Whole words, any case; punctuation counts as a space; a trailing `*` matches the start of a word; run-together repository names are split into words. Lines starting with `#` are comments.
- Rules tag every project you add by hand or by Sync stars. **Apply to all projects...** previews which projects get which tags, then applies them. Rules only ever add tags. Saved as `"tag_rules"`.

### Code
- New `src/rules.rs` and `src/dupes.rs` (no Windows code), DPAPI helpers in `src/winutil.rs`. 73 unit tests (10 new); no clippy warnings in the new code.
- Checked with the real exe on a copy of a 514-project list: token migration and reload, unknown fields kept, read-only mode with a newer `min_version` (file untouched). Not checked on screen: the Tag rules window, the duplicates view and the merge dialogs.

## [2.5.0] - 2026-11-28
Fork release: everything since upstream 2.4.0.

### Tags
- **Give projects your own tags:** right-click > *Edit tags...*, **Ctrl+T** in the list, or double-click a cell in the new **Tags** column. In the *Edit tags* window, type a tag (or several, separated by commas) and press **Enter** or the *Enter* button: it appears below as a pill; the **✕** on a pill removes it. Enter in an empty box (or *Save*) saves. With several projects selected, the pills are the tags they all share: tags you add go to all of them, tags you remove are removed from all of them, and their other tags are kept.
- New **Tags** column (last): every tag is a colored pill; tags that do not fit are summed up as *+2 more* (click it for a menu of the hidden tags). Click the header to sort A-Z by tag (click again for Z-A); untagged projects always come last.
- **Click a pill** to show only the projects with that tag. **Right-click a pill** for *Show only*, *Rename tag*, *Color* and *Delete tag*.
- **Rename a tag everywhere** (pill menu, or row menu > *Rename tag*): "Gaming" -> "Games" in every project. Renaming to a tag that already exists merges the two, with one spelling everywhere. A search or *Show:* filter on the old tag follows the rename.
- **Delete a tag everywhere** (pill menu, or row menu > *Delete tag*). Asks first; the projects stay, only the tag (and its color) goes.
- **Tag colors:** pill menu > *Color*, row menu > *Tag color*, or right-click a pill in *Edit tags*. 12 colors (Green, Amber, Blue, Purple, Red, Teal, Orange, Grey, Yellow, Pink, Indigo, Brown), shown as swatches, or *Automatic*. A color belongs to the tag (every project), follows it when it is renamed, and is the same in light and dark mode: bright, softly saturated pills with dark text (contrast 5.3:1 or better). Automatic colors come from the first 8 and never change.
- **Topics as tags:** a project's topics (GitHub, GitLab, Gitea / Forgejo) are stored when it is added or star-synced. *Edit tags* offers them under "Suggested from the project's topics" (one click adds one). Settings > **Tag new projects with their topics** (off by default) tags new projects with them right away.
- Pills are drawn smooth (anti-aliased), their text is centered on the capital letters (measured from the font, so it no longer sits up to 1 px low at 125-200% scaling), and the pill under the mouse is outlined (white in dark mode, dark in light mode) in the list, the tag search list and *Edit tags*.
- List rows are a little taller (28 px at 100% scaling) to make room for the pills.
- Tags are cleaned when saved and loaded: one line, no commas, at most 30 characters, at most 20 per project, sorted A-Z; the same tag in a different case counts as one.

### Search and filter
- The search box also matches tags, and `tag:name` matches only projects with exactly that tag.
- New **Search: All / Search: Tags** button. In Tags mode only tags are searched; separate several with commas (every one must match). A whole tag matches exactly ("Thor" does not find "Thoroughbred"); a partial one matches every tag containing it. A list of matching tags with project counts drops down under the box: click one, or Up / Down and Enter; Esc closes it. The mode is remembered between starts.
- *Show:* has a **Tag** sub-menu with every tag in use, how many projects have it and how many of those have an update (e.g. "Gaming  12 · 3 updates"), plus *No tags*.
- The status bar message about a tag filter goes away once the filter is cleared or changed.

### Update highlight
- Rows with an update are highlighted **green** by default (was yellow).
- Settings > **Highlight for projects with an update**: Green, Yellow (the old look), Blue, Teal, Purple, Pink, Orange, Red or Grey, each with its own shade for dark and light mode.

### Sync stars
- **Sync stars**: a toolbar button that adds the repositories starred by a GitHub account. Enter the username in Settings, or leave it blank with a token to sync the token owner's stars. New projects get their current release as the "seen" baseline, so a sync does not flag them all as updates. Projects added by a sync that are later unstarred can be removed on the next sync; projects added by hand are never removed.
- On launch the app syncs stars (when a username or token is set) and then checks every project for updates. The Settings option is renamed "Sync stars and check for updates when the app starts" and is on by default.
- The bottom bar shows the date and time of the last sync (a star sync or a full update check).

### Import and export
- Importing (Merge) a file with projects you already track adds that file's tags to them instead of dropping them; the status bar says how many got tags.
- Exports carry the colors of the tags they contain. Merge only colors tags that have no color yet; Replace uses the file's colors.

### Fixes
- The rename pencil no longer appears below the list (over the status bar) when hovering a row that is cut off at the bottom.

### projects.json
- New, only written when used: per project `"tags"` and `"topics"`; in `"settings"`: `"tag_colors"`, `"update_color"`, `"search_tags"`, `"topics_as_tags"`, `"github_user"`, `"last_sync"`. Older versions ignore and **drop** these when they save the file, so do not open a tagged list with an older version.

### Code
- Tag logic in `src/tags.rs`, the tag parts of the window in `src/ui/tags.rs`, so upstream changes merge with few conflicts. 63 unit tests; no clippy warnings in the new code.
- Checked on screen (Windows 11, 200% scaling, dark mode): main window with pills and *+N more*, green highlight, *Search* button, *Edit tags* with pills, ✕ buttons and topic suggestions, Settings. Not checked on screen: light mode, the hover outline, the menus with color swatches, and the tag search list.

## [2.4.0] - 2026-11-25
- **Favorites.** Right-click > *Add to favorites* / *Remove from favorites*. Favorites show a ★ before the name (display only: renaming, sorting and search use the plain name). New *Show:* item **★ Favorites** (after *All projects*); the search box still narrows it. Saved as `"favorite": true` in `projects.json`, only for starred projects.
- **Check selected** in the right-click menu re-checks only the selected projects.
- **Deleted or private repositories** now show a red *Not found (deleted or private)* error instead of "No releases published". The last known release is kept, the row appears under *Show:* Errors, and it recovers by itself when the repository is back.
- **Server errors** (HTTP 5xx, including Cloudflare 52x) show *Server down (HTTP 521). Try later.* for GitHub and other hosts.
- **Rate limit:** the run stops once, no single project is marked as an error, and the status bar says how many projects were not checked and when the limit resets. Unchecked projects keep their previous state.
- **The window remembers its size, position (also which monitor) and maximized state.** Size is stored independent of display scale; if the saved monitor is gone, the window opens on the main one; the minimum size still applies. Reset: delete the `"window"` entry under `"settings"` in `projects.json`. Older versions drop that entry when they save.
- Older versions ignore and drop the `favorite` flag when they save `projects.json`.
- Not tested on real Windows when this was written: monitor changes and maximize/restore, the ★ in the list, the Show menu separator. The logic (window placement rules, favorites, not-found and rate-limit handling) is covered by unit tests.

## [2.3.0] - 2026-11-22
- New **Source** column after Repository: GitHub, GitLab, Codeberg, or the address of your own server. Click the header to sort (GitHub, GitLab, Codeberg, then other servers A-Z; names A-Z inside each group). The search box matches the source too (type `gitlab`).
- The **Repository** column now shows `owner/repo` only; the host moved to Source. It sorts by what it shows. The **Project** column is unchanged.
- **Ctrl+A** in the list selects every listed project (a filter limits it). Before, it did nothing.
- Fix: the repository link in the About window was cut off. The window now widens to fit the address, at any display scale.
- New "Keyboard and mouse" section in the README.
- Your `projects.json` is unchanged; nothing new is saved.

## [2.2.0] - 2026-11-22
- **Search and filter.** A *Filter* row sits above the list: type to show only projects whose name or repository contains every word you typed (any case), and/or choose *Show:* All projects, Updates available, Errors, Up to date or No releases from the drop-down. Ctrl+F jumps to the box, Esc (or *Clear*) resets it, and it shows "n of m". Only the view changes; nothing is removed or saved differently. Adding a project clears the filter so the new row is visible.
- The project limit is now 2000 (was 500). Before, extra entries in `projects.json` were dropped when the file was read; adding past the limit now says the list is full.
- Not done yet: user-defined tags, and keeping several entries for the same repository (duplicates are still merged into one).
- Not tested on real Windows when this was written: the new row's layout, dark mode and Ctrl+F / Esc keys. The filter logic itself is covered by unit tests.

## [2.1.0] - 2026-11-22
- Track projects on other hosts: **GitLab** (gitlab.com or your own server, with groups and subgroups), **Codeberg**, **Gitea**, **Forgejo** and self-hosted servers of those. Paste the project URL like a GitHub one; `owner/repo` still means GitHub.
- Public repositories only, no token, and only official releases: a project with just tags (or no release yet) is refused when you add it. The optional GitHub token is sent to `github.com` only.
- Projects from other hosts show the host in the Repository column. Their release links only open on the project's own host. Older versions (Rust 2.0.0, Python 1.2.x and earlier) skip these projects when reading `projects.json` and lose them when saving, so update every copy you share the file with. GitHub-only files are unchanged.
- HTTPS and plain `http://` (only when typed so) through WinHTTP; a server certificate Windows does not trust is refused with a clear message.
- Security: names such as `..` are no longer accepted in an owner or repository name.
- The About text and the token label say that other hosts are supported and that the token is for github.com only.

## [2.0.0] - 2026-11-19
- Complete rewrite of [github-release-tracker](https://github.com/santosasarno-code/github-release-tracker) (Python / tkinter) in Rust with a native Win32 interface (no Python, no tkinter). Same features as the Python v1.1.1, same `projects.json` format.
- A single small `.exe` that needs no runtime and no installer (the C runtime is linked in).
- Windows 11 look: rounded buttons and rounded input boxes (repo, token), Segoe icons, left-aligned bold headers with sort arrows, thin row and column lines (no column lines in the empty area below the list).
- Instant, readable row selection in both light and dark mode.
- Rename: hover a project to get a pencil button, or press F2, right-click > Rename, or double-click the **Project** name. Double-clicking any other column opens the release page.
- Light / dark mode (starts with your Windows theme): icon-only button at the bottom right, the status bar tells which mode is active. Dark title bar in dark mode.
- Mark as seen uses a checkbox icon.
- Smooth window resizing: columns scale in proportion, controls move in one batch, no leftover drawing artifacts.
- HTTPS through Windows' own WinHTTP: uses the Windows certificate store and your proxy settings.
- Per-monitor DPI awareness: crisp text and icons on high-DPI screens.
- Differences from the Python version: Windows 10 or 11 only; the vertical scrollbar appears only when the list is longer than the window; the right-click menus and file dialogs use the native Windows look.
