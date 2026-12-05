<p align="center">
  <img src="docs/icon.png" width="180" alt="RepoRoost icon: a round white hen holding a tag">
</p>

<h1 align="center">🐔 RepoRoost 🐔</h1>

<p align="center">
  <b>🐣 New releases from the projects you follow, in one small Windows app. 🐣</b><br>
  GitHub · GitLab · Codeberg · Gitea · Forgejo · self-hosted servers
</p>

Keep an eye on new releases without visiting each page. Paste a repository link, press *Check for updates*, and anything with a newer release lights up. No account or token needed, no installer, no registry entries: a single portable `.exe`.

RepoRoost is a fork of **[GitHub Release Tracker](https://github.com/santosasarno-code/github-release-tracker-rs)** by santosasarno-code, a native Windows app written in Rust. All credit for the original app goes to them. RepoRoost builds on it with features for organising a large list.

![RepoRoost's main window: a list of projects with coloured tag pills; five rows with a new release are highlighted green](docs/screenshots/main.png)

<sub>Screenshots use a demo list of well-known open-source projects.</sub>

## 🐓 What RepoRoost adds

### 🐔 Tags you can actually manage
Give projects your own tags, shown as coloured pills (12 colours). Click a pill to show only that tag; right-click it to recolour it, take it off that project, or open **Tag settings**.

<p align="center"><img src="docs/screenshots/tag-menu.png" width="700" alt="Right-clicking the Games pill: Show only Games, Color, Remove Games from this project, Tag settings"></p>

Renaming or deleting a tag in *every* project lives in its own window, so a slip of the mouse can't wipe a tag out. It lists every tag with its project count.

<p align="center"><img src="docs/screenshots/tag-settings.png" width="460" alt="The Tag settings window: every tag with its project count, and buttons Rename for all projects and Delete from all projects"></p>

### 🥚 Auto-tag rules
Write one rule per line, `Tags: words`, and every project you add or star-sync is tagged for you. Words match whole words in any case, and `recomp*` matches the start of a word. *Apply to all projects...* previews what would change first. Rules only ever add tags.

<p align="center"><img src="docs/screenshots/tag-rules.png" width="560" alt="The Tag rules window with five rules, such as Emulators, Games: emulator, emulation"></p>

### 🐤 Progress you can see (and stop)
While a check or star sync runs, the bottom bar shows how far it has got, the project being checked and the updates found so far. The taskbar button fills up too, rows not reached yet read *Checking...*, and **Stop** ends it early without losing what was already checked.

![The bottom of the window during a check: rows not reached yet read Checking..., and the bar says Checking 12 of 22 (50%) with a progress bar and a Stop button](docs/screenshots/progress.png)

### 🐓 Duplicates and renamed repositories
*Show: Possible duplicates* groups forks and re-uploads of the same project (same repository name, same description, or a release link pointing at another listed project). Merge a group into one project, which keeps every tag and the favourite star, or mark it *Not duplicates*. Repositories renamed on GitHub are followed to their new address automatically.

![The Possible duplicates view: azahar-emu/azahar and SapphireRhodonite/azahar listed together](docs/screenshots/duplicates.png)

### 🐥 Two-way GitHub stars
*Sync stars* pulls in everything a GitHub account has starred. With **Two-way sync** on, adding a GitHub project stars it on your account and removing one unstars it; *Star hand-added projects...* catches up the ones you added before. Settings spells out what each mode does and which token it needs.

<p align="center"><img src="docs/screenshots/settings.png" width="460" alt="The Settings window: GitHub token, Sync stars username, the GitHub stars mode with an explanation of Read only and Two-way sync, and the Tag rules and Tag settings buttons"></p>

### 🪺 Safer by default
- The optional GitHub token is **stored encrypted** for your Windows account, never as plain text, and never exported.
- Settings written by a newer version are kept as they are, and an older version opens such a file **read-only** instead of damaging it.

## 🐔 Everyday use

**Adding projects**
- Paste a GitHub URL or `owner/repo` into the top box and press Enter.
- Links from GitLab (including your own server, groups and subgroups), Codeberg, Gitea and Forgejo work the same way. Only public repositories with official releases can be added; a project with only tags is turned away.
- *Sync stars* (set the account in Settings) adds a whole starred list at once.
- **GitHub stars: Two-way sync** (Settings > *GitHub stars*): adding a GitHub project also stars it on your account, and removing one unstars it (the Remove question says so first). *Star hand-added projects...* stars the GitHub projects you added by hand before, after asking. A note under the setting says what each mode does and which token it needs. Needs a token with **Starring: Read and write**. Projects on other hosts are never touched, and *Merge duplicates* never unstars. The default, *Read only*, leaves your stars alone.

**Checking for updates**
- *Check for updates* looks at every project. A project with a newer release shows `Update available: v1.0 -> v1.1` and its row is highlighted (green by default; Settings has eight other colours).
- While it runs, the bottom bar shows a progress bar and what's happening (`Checking 124 of 515 (23%) · owner/repo · 3 updates so far`), the taskbar button fills up, and rows not reached yet read *Checking...*. **Stop** ends it early; projects already checked keep their results. *Sync stars* shows the pages read so far and can be stopped too (nothing changes then).
- *Mark as seen* clears the highlight once you've dealt with it.
- Right-click > *Check selected* re-checks just the rows you picked.
- If a repository is deleted or made private, the row shows *Not found (deleted or private)*, keeps its last known release, and recovers on its own if the repository returns. A server error shows *Server down (HTTP 5xx). Try later.*
- If GitHub's rate limit runs out mid-check, the check stops cleanly and the status bar says how many projects were skipped and when the limit resets. A token raises the limit.

**Finding things**
- Type in the filter box (**Ctrl+F**) to narrow the list. Every word must match the name, repository, source or a tag; `tag:name` matches one tag exactly. **Esc** clears it.
- *Show:* narrows by status: All, ★ Favorites, Updates available, Errors, Up to date, No releases, Possible duplicates, or a single tag (with project and update counts).
- The *Search: All / Tags* button switches to tag-only search: separate several tags with commas, and pick from the drop-down of matching tags.
- Click any column header to sort; click again to reverse.

**Organising**
- **Rename** a project with **F2**, the pencil on hover, a double-click on its name, or right-click > *Rename*. *Reset name* restores the original.
- **Favorites**: right-click > *Add to favorites*. Favorites get a ★ and their own filter.
- **Tags**: **Ctrl+T**, a double-click on the Tags cell, or right-click > *Edit tags...*. Type a tag and press Enter to add it; click ✕ on a pill to remove it. With several rows selected, you edit the tags they share. A project's topics are offered as one-click suggestions, and Settings can tag new projects with their topics automatically.
- **Tag pills**: click one to filter by it. Right-click one to recolour it or remove it from that project (or from every selected project, when the row is part of a selection). Right-click a row > *Remove tag* does the same for the selected projects.
- **Tag settings** (Settings > *Tag settings...*, or right-click a pill or row > *Tag settings...*): every tag with its project count. *Rename for all projects...* renames a tag everywhere ("Gaming" -> "Games"; renaming onto an existing tag merges them). *Delete from all projects...* removes it from every project after asking. They live here, away from the right-click menus, so a tag isn't wiped out by a slip of the mouse.
- **Auto-tag rules**: Settings > *Tag rules...*, one rule per line in the form `Tags: words`. Words match whole words in any case; punctuation counts as a space ("dual screen" finds "dual-screen"); a trailing `*` matches the start of a word; run-together repository names are split ("DQ9Recompiled" reads as "DQ 9 Recompiled"). Rules run on every project you add or star-sync. *Apply to all projects...* previews the changes before tagging the whole list. Rules never remove tags.
- **Duplicates**: *Show:* > *Possible duplicates* groups projects with the same repository name under different owners, the same description, or a release link pointing at another listed project. Select a group and right-click > *Merge duplicates...* to keep one; it inherits every tag, the favorite star and any custom name. *Not duplicates* hides a group for good.
- **Renamed repositories**: when GitHub redirects a renamed or moved repository, the next check moves the project to its new address (unless that address is already in the list, in which case the two show up as duplicates).

**Everything else**
- Double-click a row (or *Open release page*) to open the release in your browser.
- *Import / Export* saves or loads the list as `.json`, merging or replacing. Tags and tag colours travel with it; the token never does.
- The moon / sun button at the bottom right switches dark and light mode (it starts with your Windows theme).
- The window remembers its size, position, monitor and maximized state. Columns scale with the window; drag a header border to change their proportions. Sharp at any display scale.

The app only reads release information. It never downloads or installs anything.

## 🐤 Shortcuts

| To... | Do this |
|---|---|
| Add the project in the top box | **Enter** or *Add project* |
| Go to the filter box / clear it | **Ctrl+F** / **Esc** (or *Clear*) |
| Pick a suggested tag | Click it, or **Up / Down** then **Enter** |
| Filter by a tag | Click its pill (*+2 more* lists the hidden ones) |
| Select one / toggle one / a range | Click / **Ctrl+click** / **Shift+click** or **Shift+Up / Down** |
| Select everything listed | **Ctrl+A** |
| Jump to the top / bottom | **Home** / **End** |
| Rename the selected project | **F2** (**Enter** saves, **Esc** cancels) |
| Edit tags of the selection | **Ctrl+T** |
| Open the release page | Double-click any column except Project and Tags |
| Remove the selection | **Delete** (asks first) |
| Row menu | Right-click a row (it gets selected if it wasn't) |
| Tag menu (colour, remove from this project, Tag settings) | Right-click a pill in the list |
| Copy the status bar text | Right-click it > Copy |
| Cut / copy / paste in a text box | Right-click it |

With a filter on, only the visible rows can be selected, so *Remove* and *Mark as seen* never touch hidden projects.

## 🪺 Your data

- Everything lives in `projects.json` next to the exe (or in `%APPDATA%\GitHubReleaseTracker` if that folder is read-only; the folder kept its old name so existing lists are found). Upgrading from GitHub Release Tracker: put `RepoRoost.exe` next to your `projects.json` and everything carries over, the saved token included. Portable: copy the folder and your list comes with it.
- To reset the window position, close the app and delete the `"window"` entry under `"settings"`.
- **The GitHub token is optional.** Releases are read from GitHub's public feed without one. A token raises the rate limit and lets *Sync stars* read your own stars (private ones included) with the username left blank. It is stored encrypted with Windows DPAPI as `token_protected`, can only be decrypted by your Windows account on your PC, and is only ever sent to `github.com`. A plain-text token from an older version is encrypted on first start. A read-only, public-repositories token is enough, unless you turn on two-way GitHub stars: then add **Account permissions > Starring: Read and write** (stars are changed with `PUT` / `DELETE /user/starred/<owner>/<repo>`, the only requests the app sends that change anything).
- Other hosts are read through their public APIs (GitLab `/api/v4/projects/<path>/releases`; Gitea, Forgejo and Codeberg `/api/v1/repos/<owner>/<repo>/releases`). Draft and "upcoming" releases are skipped. For an unknown server the app tries the Gitea / Forgejo API, then GitLab's. GitLab has no pre-release marker.
- Servers with a certificate Windows doesn't trust are refused; certificate checks are never turned off. `http://` is used only if you type it.
- Links stored in your data are only opened if they point at the project's own host.

**Mixing versions**
- RepoRoost (every version) and GitHub Release Tracker 2.6.0 keep unknown fields when saving, and the file records the oldest *file format* allowed to save it (`"min_version"`, still `2.6.0`: it stays on the old numbering, separate from RepoRoost's own version). A build that doesn't know a file's format opens it read-only.
- GitHub Release Tracker before 2.6.0 knows neither rule, and before 2.5.0 it throws away tags, topics and tag colours when it saves. Don't open a tagged list with an old version.
- `projects.json` still works with the original Python app (custom names need its 1.1.0 or later), but the Python app doesn't know anything this fork added and may drop it when it saves.

## 🐣 Building it yourself

You need [Rust](https://rustup.rs) (the default MSVC option) and **Build Tools for Visual Studio** with *Desktop development with C++*. The first build downloads a few crates.

1. Install both, then open a **new** terminal.
2. Run `build.bat`.
3. Find the results in `dist\`: `RepoRoost.exe`, its `.sha256`, and `release-notes-vX.Y.Z.md`.

Or by hand: `cargo test --lib` runs the tests, `cargo build --release` builds `target\release\RepoRoost.exe`. See [RELEASING.md](RELEASING.md) for publishing a release.

## 🐥 Where things are

| Path | Contents |
|---|---|
| `src/lib.rs` | Core logic with no Windows code: parsing, release lookup, update detection, import / export, sorting |
| `src/tags.rs` | Tag logic: cleaning, search, rename / delete, colours, pill layout |
| `src/rules.rs` | Auto-tag rule format and matching |
| `src/dupes.rs` | Duplicate detection, merging and rename following |
| `src/tests.rs` | Unit tests for all of the above |
| `src/ui.rs`, `src/ui/tags.rs`, `src/dialogs.rs` | The Win32 windows |
| `src/http.rs`, `src/winutil.rs` | HTTPS through WinHTTP; Windows helpers including token encryption |
| `app.rc`, `app.manifest`, `icon.ico`, `build.rs` | Icon, version info and manifest |
| `docs/` | The icon at full size (`icon.png`, 1024 px) and the README screenshots |
| `build.bat`, `tools/release-notes.ps1`, `.github/workflows/build.yml` | Local build, release notes, cloud build |

## 🥚 License

MIT, see [LICENSE](LICENSE). Original work © santosasarno-code; RepoRoost changes © are-gar.
