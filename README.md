# GitHub Release Tracker (Rust edition)

A small, portable Windows app that tracks the latest release of the projects you care about (GitHub, GitLab, Codeberg, Gitea / Forgejo and self-hosted servers) and tells you when a new one appears. No account, no login, and no token needed.

> **Rewrite notice:** this project is a complete rewrite, in Rust with a native Win32 interface, of my earlier Python / tkinter app **[github-release-tracker](https://github.com/santosasarno-code/github-release-tracker)**. It has the same features and uses the same `projects.json`, so you can switch between the two without losing your list. The Python version stays available.

It ships as one small `.exe` with nothing to install.

🇮🇩 [Baca dalam Bahasa Indonesia](README.id.md)

## Features

- Add a project by pasting a GitHub URL or `owner/repo`
- **Other hosts, same way.** Paste the URL of a project on **GitLab** (`gitlab.com` or your own server, including groups and subgroups), **Codeberg**, **Gitea**, **Forgejo** or any self-hosted server of those. Public repositories only, no token. Only **official releases** are tracked: a project that has just tags (or nothing yet) is refused when you add it
- See the project name, repository, current release, publish date and status at a glance
- **Check for updates** refreshes every project; a newer release is highlighted as `Update available: v1.0 -> v1.1`
- **Mark as seen** clears the highlight once you have dealt with an update
- Double-click a project row (or use **Open release page**) to open its release page in your browser; double-clicking the **Project** name renames it instead
- **Rename** a project: click the pencil that appears when you hover it, or select it and press **F2**, or right-click > Rename, or double-click the name. *Reset name* brings the GitHub name back
- Click the **Project**, **Repository**, **Source**, **Published**, **Status** or **Tags** header to sort (click again to reverse)
- The **Source** column tells where each project lives (GitHub, GitLab, Codeberg, or your own server's address); click its header to sort by it. The search box matches it too.
- **Filter** the list: type in the search box (Ctrl+F jumps there, Esc clears it) to show only projects whose name or repository contains every word you typed, and/or pick *Show:* All projects / ★ Favorites / Updates available / Errors / Up to date / No releases. It only changes what is listed; nothing is removed or saved differently. The box shows "n of m".
- **Favorites**: right-click > *Add to favorites* (works on several selected rows; *Remove from favorites* when all selected already are). Favorites show a ★ before the name; the star is only drawn, so renaming, sorting and searching use the plain name. Show only them with *Show:* ★ Favorites.
- **Tags**: give projects your own tags (right-click > *Edit tags...*, **Ctrl+T**, or double-click the **Tags** cell). In the window, type a tag and press **Enter**: it becomes a pill; click the ✕ on a pill to remove it. Click a pill in the list to show only projects with that tag; right-click it to rename the tag in every project ("Gaming" -> "Games"; renaming to an existing tag merges the two). The *Search: All / Tags* button next to the search box switches to tags-only search (several tags: separate with commas), with a drop-down list of matching tags to click. With several rows selected, the box shows the tags they share: tags you add go to all of them, tags you delete are removed from all, other tags stay. The **Tags** column shows them as coloured pills (each tag keeps its colour; tags that do not fit show as *+2 more*) and sorts A-Z (untagged projects last). The search box matches tags too; type `tag:name` to match one tag exactly. *Show:* > *Tag* lists every tag in use (with counts) plus *No tags*. Saved as `"tags": [...]` in `projects.json`, only for tagged projects. Up to 20 tags per project, 30 characters each; the same tag in a different case counts as one.
- Rows with an update are highlighted green; pick another color in **Settings > Highlight for projects with an update** (Green, Yellow, Blue, Teal, Purple, Pink, Orange, Red, Grey).
- **Topics as tags**: a project's GitHub / GitLab / Gitea topics are offered as one-click tags in *Edit tags*; Settings > *Tag new projects with their topics* tags new projects with them automatically. Right-click a pill > *Delete tag* removes a tag from every project. *Show:* > *Tag* shows how many projects of each tag have an update. Imports keep tags (and exports carry tag colors).
- **Check selected** (right-click): re-check only the selected projects. *Check for updates* still checks all.
- A project whose repository was **deleted or made private** shows a red *Not found (deleted or private)* error, keeps its last known release, and recovers by itself when the repository is back. A server that is down shows *Server down (HTTP 5xx). Try later.*
- When the **GitHub rate limit** is reached the run stops, no single project is marked as an error, and the status bar says how many projects were not checked and when the limit resets. Add a token in Settings for a higher limit.
- The window **remembers its size, position (also which monitor) and maximized state**. If that monitor is gone it opens on the main one. To reset it, close the app and delete the `"window"` entry under `"settings"` in `projects.json`.
- **Sync stars** adds every repository starred by a GitHub account. Set the username in **Settings** (or leave it blank and use a token to sync the token owner's stars, private ones included). Repositories you unstar later can be removed on the next sync; projects you added yourself are never removed
- **Auto-tag rules** (Settings > *Tag rules...*): one rule per line, `Tags: words`, e.g. `Port, Games: recomp*, static recompilation, native port`. Projects whose name, description or topics contain one of the words get the tags. Words match whole words in any case, punctuation counts as a space ("dual screen" finds "dual-screen"), a `*` at the end matches the start of a word, and run-together repository names are split ("DQ9Recompiled" is "DQ 9 Recompiled"). Rules tag every project you add or star-sync; *Apply to all projects...* shows what would change, then tags the whole list. Rules only ever add tags
- **Possible duplicates** (*Show:* > *Possible duplicates*): projects with the same repository name under different owners, the same description, or a release link that points at another listed project, listed group by group. Right-click > **Merge duplicates...** keeps one (the working one with the newest release, or the row you right-clicked) and gives it every tag, the favorite star and a custom name; **Not duplicates** stops listing them together
- **Renamed repositories** are followed: when a GitHub repository was renamed or moved, its release links point at the new address and the next check updates the project to it (unless the new address is already listed; then the two show up as possible duplicates)
- **Import / Export** the list as `.json` (merge or replace on import; the token is never exported)
- **Light / dark** mode: click the moon / sun icon at the bottom right (starts with your Windows theme)
- Columns resize in proportion when you resize the window; drag a column border to change the proportions
- Per-monitor DPI aware; thin separator lines between rows and columns
- Portable: one `.exe`, no installer, no registry entries. Data is `projects.json` next to the exe (falls back to `%APPDATA%\GitHubReleaseTracker` if that folder is read-only)

The app only reads release information. It never downloads or installs anything.

## Keyboard and mouse

### Adding and filtering
| Action | How |
|---|---|
| Add the project in the top box | **Enter**, or the *Add project* button |
| Jump to the Filter box | **Ctrl+F** |
| Search tags only / everything | The *Search: All / Tags* button left of the Filter box |
| Pick a suggested tag (Tags mode) | Click it, or **Up / Down** then **Enter**; **Esc** closes the list |
| Show only projects with a tag | Click its pill in the **Tags** column (*+2 more* lists the hidden ones) |
| Clear the filter (text and status) | **Esc** in the Filter box, or the *Clear* button |

### Selecting projects
| Action | How |
|---|---|
| Select one | Click a row |
| Add or remove one row from the selection | **Ctrl+click** |
| Select a range | **Shift+click**, or **Shift+Up / Down** |
| Jump to the first / last project | **Home** / **End** |
| Move the selection | **Up / Down** |
| Select every listed project | **Ctrl+A** |

Only the rows you can see are selected, so with a filter on, *Remove* and *Mark as seen* act on those rows only.

### Working with projects
| Action | How |
|---|---|
| Rename the selected project | **F2**, or double-click the **Project** name, or the pencil that appears when you hover a row, or right-click > Rename |
| Save / cancel a rename | **Enter** / **Esc** |
| Open the release page | Double-click any column except **Project** and **Tags**, or *Open release page* |
| Remove the selected projects | **Delete**, or *Remove* (always asks first) |
| Change a tag's color | Right-click its pill (Tags column or *Edit tags* window) > *Color*, or right-click a row > *Tag color* > the tag. *Automatic* goes back to the default color |
| Delete a tag from every project | Right-click its pill > *Delete tag...*, or right-click a row > *Delete tag* > the tag (asks first) |
| Add a project's topics as tags | In *Edit tags*, click a topic under "Suggested from the project's topics" |
| Rename a tag in every project | Right-click its pill > *Rename tag...*, or right-click a row > *Rename tag* > the tag. Renaming to an existing tag merges them |
| Edit tags of the selected projects | **Ctrl+T**, or double-click the **Tags** cell, or right-click > Edit tags... |
| Row menu | **Right-click** a row: Open release page, Open repository, Check selected, Mark as seen, Add to favorites, Edit tags, Rename tag, Tag color, Delete tag, Rename, Reset name, Include pre-releases, Remove. Right-clicking a row that is not selected selects it first |

### The list and window
| Action | How |
|---|---|
| Sort | Click the **Project**, **Repository**, **Source**, **Published**, **Status** or **Tags** header; click again to reverse |
| Resize a column | Drag the border in the header |
| Scroll | Mouse wheel |
| Copy the status text | **Right-click** the status bar > Copy |
| Text boxes | Right-click for Cut / Copy / Paste / Select all |
| Switch dark / light | The moon / sun button at the bottom right |

## What you need

| I want to... | You need |
|---|---|
| **Just use the app** | Windows 10 or 11 and an internet connection. Nothing else. |
| **Build the `.exe` myself** (`build.bat`) | [Rust](https://rustup.rs) (default "MSVC" option) and **Build Tools for Visual Studio** with the workload *Desktop development with C++* (it includes the Windows SDK). Internet for the first build (downloads a few crates). |

## Build it

1. Install the two things above, then open a **new** window.
2. Double-click `build.bat`.
3. The result is in `dist\`:
   - `GitHubReleaseTracker.exe`
   - `GitHubReleaseTracker.exe.sha256`
   - `release-notes-vX.Y.Z.md` (paste into the GitHub release)

See [RELEASING.md](RELEASING.md) for the release steps, including the GitHub Actions option.

By hand: `cargo test --lib` runs the logic tests, `cargo build --release` builds `target\release\github-release-tracker.exe`.

## Settings and data

- `projects.json` is compatible with the Python version in both directions (custom names are ignored by Python versions older than 1.1.0).
- The optional GitHub token (Settings) is stored **encrypted for your Windows account** (DPAPI) in `projects.json` as `token_protected`, and never exported. It cannot be decrypted by another Windows account or on another PC: there the app says so and works without it. A token saved in plain text by an older version is encrypted the first time this version starts. Normal use does not need it: releases are read from GitHub's public feed. It is sent to `github.com` only, never to another host.
- Projects on other hosts are read through that host's public API (GitLab: `/api/v4/projects/<path>/releases`, Gitea / Forgejo / Codeberg: `/api/v1/repos/<owner>/<repo>/releases`). Draft releases and GitLab "upcoming" releases are ignored. For a server it does not know, the app tries the Gitea / Forgejo API first and then GitLab's, once, when you add the project. No token is ever sent to these hosts (the optional GitHub token is used for `github.com` only).
- Links stored in your data are only opened if they point to the project's own host.
- Other hosts: public repositories only (no token), official releases only (not bare tags), and there is no pre-release marker on GitLab. A self-hosted server with a certificate Windows does not trust is refused (the app never turns certificate checks off). A `http://` address is used only if you type it that way.
- From 2.6.0 on, fields the app does not know (written by a newer version) are kept as they are when it saves, and the file carries a `"min_version"`: a version older than that opens the file **read-only** and saves nothing, so nothing is lost. Versions before 2.6.0 do not know either rule.
- Versions older than 2.5.0 ignore and **drop** tags, topics, tag colors and the new settings (update highlight, search mode) when they save `projects.json`. Do not open a tagged list with an older version.
- Older versions (before this one) do not understand projects from other hosts: they skip them when reading `projects.json` and drop them when saving. Use the new version everywhere you share the file.

## Project layout

| Path | What it is |
|---|---|
| `src/lib.rs` | All logic without Windows code: parsing, release lookup, update detection, import/export, sorting. Unit-tested (`src/tests.rs`) |
| `src/tags.rs` | Tag logic without Windows code: cleaning, search, rename / delete, colors, pill layout math. Unit-tested too |
| `src/rules.rs` | Auto-tag rules without Windows code: the rule text format and matching. Unit-tested too |
| `src/dupes.rs` | Renamed repositories and possible duplicates without Windows code: detection, grouping, merging. Unit-tested too |
| `src/ui.rs`, `src/dialogs.rs` | The Win32 windows |
| `src/ui/tags.rs` | The tag parts of the main window: pills, tag search and suggestions, tag menus |
| `src/http.rs` | HTTPS with WinHTTP |
| `app.rc`, `app.manifest`, `icon.ico`, `build.rs` | Icon, version info, DPI and modern-controls manifest |
| `build.bat`, `tools/release-notes.ps1` | Local build and release notes |
| `.github/workflows/build.yml` | Manual cloud build |

## License

MIT. See [LICENSE](LICENSE).
