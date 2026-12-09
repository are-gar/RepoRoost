<p align="center">
  <img src="docs/icon.png" width="180" alt="RepoRoost icon: a low-poly white rooster in black glasses, with a speech bubble holding a bell">
</p>

<h1 align="center">🐔 RepoRoost 🐔</h1>

<p align="center">
  <b>🐣 New releases from the projects you follow, on Windows and Android. 🐣</b><br>
  GitHub · GitLab · Codeberg · Gitea · Forgejo · self-hosted servers
</p>

Keep an eye on new releases without visiting each page. Paste a repository link, press *Check for updates*, and anything with a newer release lights up. No account or token needed.

- **Windows:** a single portable `.exe`. No installer, no registry entries.
- **Android:** a small app for Android 8.0 and newer, with background checks that notify you of new releases. Move your list between the two with *Export* and *Import*.

RepoRoost is a fork of **[GitHub Release Tracker](https://github.com/santosasarno-code/github-release-tracker-rs)** by santosasarno-code, a native Windows app written in Rust. All credit for the original app goes to them. RepoRoost builds on it with features for organising a large list.

![RepoRoost's main window in light mode: a navy sidebar with New releases, the tabs Main, Games and Self-hosted and the tags; the Main tab's projects in the middle, three rows with a new release tinted sky blue with a marigold stripe and the new version in a magenta badge; on the right, obs-studio's details with its release notes](docs/screenshots/main.png)

<sub>Screenshots use a demo list of well-known open-source projects.</sub>

## 📱 RepoRoost for Android

The same list on your phone or gaming handheld, using the same core as the Windows app. It works upright or sideways, and with Obtainium.

- **Tabs** on the navy band under the top bar, led by **New releases** (every project with an update, from every tab). Tap one to show it, swipe the list sideways for the next, long-press for its menu.
- **Tap a project** for its details sheet: the new release, *Mark as seen*, the release page and repository, the release notes, its tags, and the rest of its actions.
- **Tap and hold a project to drag it.** A line shows where it will land; drop it on a tab to move it there.
- **Background checks** (hourly to daily) with a notification for new releases.
- **Release notes** of the current release, in the details sheet (read on request without a token).
- **Share a link** from your browser to add a project.
- **Light, Dark and Black (OLED)** themes, or follow the system.
- **Landscape and handhelds** such as Retroid Pocket and AYN Odin: held sideways, the tabs sit in a sidebar beside the list and the details open from the right. It works with a **controller or D-pad**: A opens, B goes back, L1 / R1 switch tabs, X checks, Y searches, Start opens the menu, and holding A on a project moves it.
- **Add to Obtainium**: if you use [Obtainium](https://github.com/ImranR98/Obtainium) to install apps from their releases, a project's details sheet can hand it the repository (the button shows only when Obtainium is installed).
- *Import* a list exported from Windows (or *Export* one back), with tags, colours, rules and tabs. Merge or Replace.
- **Server mode** (Settings > Server...): use the list of your own [RepoRoost server](#-reporoost-server-docker) instead of the one on the phone. The server checks on its own schedule; the app shows and changes its list and can notify you about new releases. Disconnect to get the phone's own list back.

<table>
  <tr>
    <td><img src="docs/screenshots/android-main.png" width="200" alt="RepoRoost on Android in light mode: a navy top bar with New releases, Main, Games and Self-hosted; projects with initials avatars, three with a new release tinted sky blue with a marigold stripe and the new version in a magenta badge"></td>
    <td><img src="docs/screenshots/android-drag.png" width="200" alt="Dragging ComfyUI: a small name pill follows the finger and a magenta line shows where it will land"></td>
    <td><img src="docs/screenshots/android-menu.png" width="200" alt="The details sheet of obs-studio: New release 32.1.2 to 33.0.3, Mark as seen, Release and Repo buttons, the release notes, its tags, and the actions row scrolled to Favorite, Check now, Add to Obtainium and Remove"></td>
    <td><img src="docs/screenshots/android-black.png" width="200" alt="The Black (OLED) theme on the Games tab"></td>
  </tr>
  <tr>
    <td align="center"><sub>Tabs and updates</sub></td>
    <td align="center"><sub>Drag to rearrange</sub></td>
    <td align="center"><sub>Details sheet and Add to Obtainium</sub></td>
    <td align="center"><sub>Black (OLED) theme</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td><img src="docs/screenshots/android-landscape.png" width="410" alt="RepoRoost held sideways on a handheld-sized screen: a navy sidebar with the rooster, Add, Check and menu buttons, then New releases, Main, Games, Self-hosted and New tab, and the status at the bottom; on the right the search bar and the Main tab's projects, with their tags at the end of the owner/repo line"></td>
    <td><img src="docs/screenshots/android-landscape-details.png" width="410" alt="The same landscape screen with obs-studio's details open from the right edge at full height: New release 32.1.2 to 33.0.3, Mark as seen, Release and Repo, its tags, and the actions Favorite, Check now, Add to Obtainium and Remove above the release notes"></td>
  </tr>
  <tr>
    <td align="center"><sub>Landscape, for handhelds like Retroid Pocket and AYN Odin (controller ready)</sub></td>
    <td align="center"><sub>Details from the side, with <b>Add to Obtainium</b></sub></td>
  </tr>
</table>

To install, download `RepoRoost-Android-<version>.apk` from [Releases](https://github.com/are-gar/RepoRoost/releases) and open it on your phone (Android asks you to allow installs from that app once).

## 🐓 RepoRoost server (Docker)

A self-hosted web version for your home server: the same list and core in a browser (PC or phone, light and dark), with checks that run on the server on a schedule. One password login; the GitHub token stays on the server. The Android app can use it as its list (server mode). Build the image from this repository with `docker build -f server/Dockerfile -t reporoost-server .` and see [server/README.md](server/README.md) for the compose file. Keep it on your LAN or VPN.

## 🐓 What RepoRoost adds

### 🐣 Fast checks that go easy on the rate limit
- **With a token, GitHub projects are checked 50 at a time** through GitHub's GraphQL API: a list of 500 takes about ten requests instead of five hundred.
- Everything else is checked **several projects at once**.
- Every answer is remembered with its ETag. The next check asks "changed since?", and GitHub answers *Not modified* for free (no rate-limit cost), so checking an unchanged list costs almost nothing.
- If the rate limit runs out anyway, the projects that were not reached are **checked automatically once it resets**. Windows uses a timer, and Android a one-off background job.

### 🐔 Tags you can actually manage
Give projects your own tags, shown as coloured pills (12 colours). Click a pill to show only that tag; right-click it to recolour it, take it off that project, or open **Tag settings**.

<p align="center"><img src="docs/screenshots/tag-menu.png" width="700" alt="Right-clicking the 3DS pill of azahar: Show only 3DS, Color, Remove 3DS from this project, Tag settings"></p>

Renaming or deleting a tag in *every* project lives in its own window, so a slip of the mouse can't wipe a tag out. It lists every tag with its project count.

<p align="center"><img src="docs/screenshots/tag-settings.png" width="460" alt="The Tag settings window: every tag with its project count, and buttons Rename for all projects and Delete from all projects"></p>

### 🐣 Tabs
Group projects into your own tabs (Games, Tools, Work...) with a colour each. New projects land in the built-in **Main** tab; move one into a tab of yours (right-click > *Move to tab*) and it leaves Main, so every project is in exactly one tab. *Check for updates* checks just the tab you're on (right-click Main > *Check all projects* checks every tab), and each tab shows how many updates it has. Right-click a tab to check it, rename it, recolour it, give it a rule, move it or delete it (its projects go back to Main). Projects added while a tab is shown go into that tab.

**Tab rules** move projects for you. Give the Games tab the rule `Emulators, Games`, and any project in Main that gets one of those tags moves into Games. That covers tags from *Edit tags*, auto-tag rules, adding, star sync and import. A project you put somewhere yourself stays where it is.

**Show > Search all tabs** makes a search or Show filter look in every tab, not just the one shown. The Repository column then names each project's tab (`owner/repo · in Games`), so *Possible duplicates* can pair a project in Main with one in another tab.

<p align="center"><img src="docs/screenshots/tab-menu.png" width="620" alt="Right-clicking the Games tab in the sidebar: Check this tab, Rename, Color with a swatch for each colour, Tab rule, Move left, Move right, Delete tab, New tab"></p>

### 🥚 Auto-tag rules
Write one rule per line, `Tags: words`, and every project you add or star-sync is tagged for you. Words match whole words in any case, and `recomp*` matches the start of a word. *Apply to all projects...* previews what would change first. Rules only ever add tags.

<p align="center"><img src="docs/screenshots/tag-rules.png" width="560" alt="The Tag rules window with five rules, such as Emulators, Games: emulator, emulation"></p>

### 🐤 Progress you can see (and stop)
While a check or star sync runs, the bottom bar shows how far it has got, the project being checked and the updates found so far. The taskbar button fills up too, rows not reached yet read *Checking...*, and **Stop** ends it early without losing what was already checked.

![The list during a check: rows not reached yet read Checking..., and the bar under the list says Checking 1 of 8 (0%) with a progress bar and a Stop button](docs/screenshots/progress.png)

### 🐓 Duplicates and renamed repositories
*Show: Possible duplicates* groups forks and re-uploads of the same project (same repository name, same description, or a release link pointing at another listed project). It looks in the tab shown; after a full check the status bar says if there are any. Merge a group into one project, which keeps every tag and the favourite star, or mark it *Not duplicates*. Repositories renamed on GitHub are followed to their new address automatically.

![The Possible duplicates view on the Games tab: azahar-emu/azahar and SapphireRhodonite/azahar listed together, with the sidebar on the left and azahar's details on the right](docs/screenshots/duplicates.png)

### 🐤 Release notes
Right-click a project > **Release notes...** shows the notes of its current release as plain text, with the downloads and their sizes, and a button that opens the release page. They are read when you ask (when the API limit has run out, GitHub's release feed supplies them). The Android app has the same thing in each project's menu.

<p align="center"><img src="docs/screenshots/release-notes.png" width="560" alt="The Release notes window for OBS Studio 33.0.3: the notes as plain text with headings and bullets, with Open release page and Close buttons"></p>

### 🪺 Runs quietly in the background
Settings > **Check every project for updates while running** (every hour up to once a day) and **Keep running in the notification area when closed**. Closing or minimizing the window then leaves a small hen in the notification area. Click it to bring the window back; right-click it to check now or exit. New releases found by a scheduled check, or while the window is hidden, pop up as a notification; click it to see them.

### 🐥 Two-way GitHub stars
*Sync stars* pulls in everything a GitHub account has starred. With **Two-way sync** on, adding a GitHub project stars it on your account and removing one unstars it; *Star hand-added projects...* catches up the ones you added before. Settings spells out what each mode does and which token it needs.

<p align="center"><img src="docs/screenshots/settings.png" width="460" alt="The Settings window: GitHub token, Sync stars username, the GitHub stars mode with an explanation of Read only and Two-way sync, checking while running, keeping running in the notification area, and the Tag rules and Tag settings buttons"></p>

### 🪺 Safer by default
- The optional GitHub token is **stored encrypted** for your Windows account, never as plain text, and never exported.
- Settings written by a newer version are kept as they are, and an older version opens such a file **read-only** instead of damaging it.

## 🐔 Everyday use

**The window**
- On the left, the **sidebar**: *New releases* (every project with an update, from every tab), your tabs with their update counts, your tags in their colours, led by *No tags* (click one to show only those projects, from every tab, again to show all; right-click a tag for *Show only*, *Color* and *Tag settings*), when the list was last checked, and *Sync stars*, *Import*, *Export*, *Settings* and the dark / light switch.
- In the middle, the tab's projects. Rows with a new release are tinted and get a marigold stripe; the new version is shown in a magenta badge.
- On the right, the **details panel** for the selected project: its description, the new release, *Mark as seen*, *Release page*, *Repository*, the release notes, its tags, *Edit tags* and *Remove*. Notes are read as you select a project when a token is set, or with *Load release notes* without one. When the window is too narrow for the panel it steps aside and the list gets the room (Source and Last checked are only listed then; the panel shows them otherwise).

**Adding projects**
- Paste a GitHub URL or `owner/repo` into the *Add a project* box at the top and press Enter.
- Links from GitLab (including your own server, groups and subgroups), Codeberg, Gitea and Forgejo work the same way. Only public repositories with official releases can be added; a project with only tags is turned away.
- *Sync stars* (set the account in Settings) adds a whole starred list at once.
- **GitHub stars: Two-way sync** (Settings > *GitHub stars*): adding a GitHub project also stars it on your account, and removing one unstars it (the Remove question says so first). *Star hand-added projects...* stars the GitHub projects you added by hand before, after asking. A note under the setting says what each mode does and which token it needs. Needs a token with **Starring: Read and write**. Projects on other hosts are never touched, and *Merge duplicates* never unstars. The default, *Read only*, leaves your stars alone.

**Checking for updates**
- *Check for updates* looks at every project in the tab you're on (right-click Main > *Check all projects* for every tab; the check on launch does them all too). On Android, pull the list down to check the tab shown. A project with a newer release shows `Update available: v1.0 -> v1.1` and its row is highlighted (sky blue with a marigold stripe by default; Settings has nine other colours).
- While it runs, the bottom bar shows a progress bar and what's happening (`Checking 124 of 515 (23%) · owner/repo · 3 updates so far`), the taskbar button fills up, and rows not reached yet read *Checking...*. **Stop** ends it early; projects already checked keep their results. *Sync stars* shows the pages read so far and can be stopped too (nothing changes then).
- *Mark as seen* clears the highlight once you've dealt with it.
- Right-click > *Check selected* re-checks just the rows you picked.
- If a repository is deleted or made private, the row shows *Not found (deleted or private)*, keeps its last known release, and recovers on its own if the repository returns. A server error shows *Server down (HTTP 5xx). Try later.*
- If GitHub's rate limit runs out mid-check, the check stops cleanly, and the status bar says how many projects were left and when they will be checked: automatically, once the limit resets. A token raises the limit, and with one, GitHub projects are checked 50 at a time.
- After a check, the status bar says how many answers came through GraphQL and how many were *unchanged since the last check* (answered from the ETag cache at no rate-limit cost).
- Right-click > *Release notes...* shows the notes of the current release.

**Finding things**
- Type in the filter box (**Ctrl+F**) to narrow the list. Every word must match the name, repository, source or a tag; `tag:name` matches one tag exactly and `no:tags` finds projects without tags (on Android too). **Esc** clears it; Enter, or a click anywhere outside the box, leaves it.
- *Show:* narrows by status: All, ★ Favorites, Updates available, Errors, Up to date, No releases, Possible duplicates, or a single tag (with project and update counts). *Search all tabs* (at the bottom of that menu) makes the search and the filter look in every tab.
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
- Double-click a row (or *Release page* in the details panel) to open the release in your browser.
- *Import / Export* saves or loads the list as `.json`, merging or replacing. Tags, tag colours, auto-tag rules and tabs travel with it; the token never does. The same file moves a list between Windows and Android.
- *Dark mode* / *Light mode* at the bottom of the sidebar switches the theme (it starts with your Windows theme).
- The window remembers its size, position, monitor and maximized state. Columns scale with the window; drag a header border to change their proportions. Sharp at any display scale.

The app only reads release information. It never downloads or installs anything.

## 🐤 Shortcuts

| To... | Do this |
|---|---|
| Add the project in the *Add a project* box | **Enter** or *Add project* |
| Go to the filter box / clear it | **Ctrl+F** / **Esc** (or *Clear*) |
| Pick a suggested tag | Click it, or **Up / Down** then **Enter** |
| Filter by a tag | Click its pill in the list or its chip in the sidebar (*+2 more* lists the hidden ones) |
| Projects without tags | Type `no:tags` in the search box, or click *No tags* in the sidebar |
| Tag menu in the sidebar (show only, colour, Tag settings) | Right-click a tag chip |
| Select one / toggle one / a range | Click / **Ctrl+click** / **Shift+click** or **Shift+Up / Down** |
| Select everything listed | **Ctrl+A** |
| Jump to the top / bottom | **Home** / **End** |
| Rename the selected project | **F2** (**Enter** saves, **Esc** cancels) |
| Edit tags of the selection | **Ctrl+T** |
| Next / previous tab | **Ctrl+Tab** / **Ctrl+Shift+Tab** |
| Tab menu (check, rename, colour, tab rule, move, delete) | Right-click a tab in the sidebar |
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
- Answers to release lookups are remembered with their ETags in `reporoost-cache.json` next to `projects.json` (about 1-2 MB for 500 projects). Deleting it is harmless: the next check simply asks for everything again.
- **The GitHub token is optional.** Releases are read from GitHub's public feed without one. A token makes checks faster (GraphQL, 50 projects per request), raises the rate limit and lets *Sync stars* read your own stars (private ones included) with the username left blank. It is stored encrypted with Windows DPAPI as `token_protected`, can only be decrypted by your Windows account on your PC, and is only ever sent to `github.com`. A plain-text token from an older version is encrypted on first start. A read-only, public-repositories token is enough, unless you turn on two-way GitHub stars: then add **Account permissions > Starring: Read and write** (stars are changed with `PUT` / `DELETE /user/starred/<owner>/<repo>`, the only requests the app sends that change anything).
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

Or by hand: `cargo test -p reporoost-core` runs the tests, `cargo build --release` builds `target\release\RepoRoost.exe`. See [RELEASING.md](RELEASING.md) for publishing a release.

### Android

`build-android.bat` builds `dist\RepoRoost-Android-<version>.apk`, an installable app for Android 8.0 and newer. It needs Rust, a JDK 17+ and the Android SDK with build-tools, `platforms;android-34` and an NDK (no Gradle or Android Studio). The Android app uses the same core (`core/`) through a small JNI bridge (`android/rust`); its screens are in `android/app`. Its version is its own, in `android/rust/Cargo.toml`.

On a phone, dropping a dragged project between two others rearranges the list (it switches to *Sort by > My order*); dropping it on *Main* takes it out of its tab, and on *+* puts it in a new tab. Pull the list down (at its top) to check the tab shown for updates.

The first build creates a signing key in `android\signing\`. **Keep a backup of that folder**: phones that have the app installed only accept updates signed with the same key. It is never committed.

## 🐥 Where things are

| Path | Contents |
|---|---|
| `core/src/lib.rs` | Core logic, crate `reporoost-core` (no Windows code, so it can also back other ports such as Android): parsing, release lookup, update detection, import / export, sorting |
| `core/src/tags.rs` | Tag logic: cleaning, search, rename / delete, colours, pill layout |
| `core/src/rules.rs` | Auto-tag rule format and matching |
| `core/src/dupes.rs` | Duplicate detection, merging and rename following |
| `core/src/tabs.rs` | Tabs: add / rename / delete / colour, tab rules, moving projects, import merging |
| `core/src/check.rs` | The check engine: GraphQL batches, parallel workers, resuming after the rate limit, schedule times |
| `core/src/cache.rs`, `core/src/notes.rs` | The ETag cache (conditional requests); release notes as plain text |
| `core/src/tests.rs` | Unit tests for all of the above |
| `src/ui.rs`, `src/ui/*.rs`, `src/dialogs.rs` | The Win32 windows: `jobs.rs` checks and star sync, `tray.rs` the notification-area icon and schedule, `side.rs` the sidebar, header and details panel, `tabs.rs` tabs, `tags.rs` tag pills, `draw.rs` owner-drawn parts, `files.rs` import / export |
| `src/http.rs`, `src/winutil.rs` | HTTPS through WinHTTP; Windows helpers including token encryption |
| `android/rust`, `android/app`, `android/build.ps1` | The Android app: JNI bridge to the core, Java screens, APK build script |
| `app.rc`, `app.manifest`, `icon.ico`, `build.rs` | Icon, version info and manifest |
| `docs/` | The icon at full size (`icon.png`, 1024 px) and the README screenshots (Windows and Android) |
| `build.bat`, `tools/release-notes.ps1` | Local build and release notes |
| `.github/workflows/ci.yml`, `build.yml` | CI on every push (core tests, Windows exe, Android APK); a manual cloud build |
| `tools/win-test.ps1`, `tools/Shot.cs`, `tools/android-test.sh` | Test and screenshot helpers: drive the Windows app with window messages and PrintWindow (never simulated input), and the emulator with adb |
| `build-android.bat` | Android build (calls `android/build.ps1`) |
| `server/` | The web version for Docker, crate `reporoost-server`: web server, login, checks and scheduler (`src/`), the web page (`web/`), `Dockerfile` |

## 🥚 License

MIT, see [LICENSE](LICENSE). Original work © santosasarno-code; RepoRoost changes © are-gar.
