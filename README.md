<p align="center">
  <img src="docs/icon.png" width="180" alt="RepoRoost icon: a low-poly white rooster in black glasses, with a speech bubble holding a bell">
</p>

<h1 align="center">🐔 RepoRoost 🐔</h1>

<p align="center">
  <b>🐣 New releases from the projects you follow, on your own server and on Android. 🐣</b><br>
  GitHub · GitLab · Codeberg · Gitea · Forgejo · self-hosted servers
</p>

Keep an eye on new releases without visiting each page. Paste a repository link, and anything with a newer release lights up. No account or token needed.

- **RepoRoost server (Docker):** a self-hosted web app for your home server. Use it from any browser, on a PC or a phone. The server checks for updates on its own schedule, for example every day at 7:00.
- **Android:** a small app for Android 8.0 and newer, with background checks that notify you of new releases. It can keep its own list, or show and change your server's list (server mode).

RepoRoost is a fork of **[GitHub Release Tracker](https://github.com/santosasarno-code/github-release-tracker-rs)** by santosasarno-code, a native Windows app written in Rust. All credit for the original app goes to them. RepoRoost builds on it with features for organising a large list. *RepoRoost no longer has a Windows app: Windows 1.5.0 (on the [Releases](https://github.com/are-gar/RepoRoost/releases) page) was the last one. Use the server in a browser instead; Export in the Windows app and Import on the server moves your list over.*

![RepoRoost in a browser, light mode: a navy sidebar with New releases, All projects, the tabs Main, Games and Self-hosted and the tags; the Main tab's projects in the middle, four rows with a new release tinted sky blue with a marigold stripe and the new version in a magenta badge; on the right, obs-studio's details with its release notes](docs/screenshots/web-main.png)

<sub>Screenshots use a demo list of well-known open-source projects.</sub>

## 🐓 RepoRoost server (Docker)

The list in your browser, served from your own machine. One password login. The GitHub token stays on the server and never reaches the browser.

- **Scheduled checks:** *Check daily at* one or more times (`07:00`, or `07:00, 19:30`, in the server's time zone), or *Check for updates every* 1 to 24 hours. A server that was off at that time checks once when it is back the same day. Projects a rate limit left out are checked as soon as it resets.
- **New releases** (every project with an update, from every tab) and **All projects** (every project from every tab), at the top of the sidebar. *All projects* is a filter: your tabs stay as they are, and a project added while it is shown goes to **Main**, as usual. The *Main | All projects* switch above the list does the same (on a phone too).
- **Drag the handle (⋮⋮) on a project** to rearrange the list (it switches to *My order*), or drop it on a tab in the sidebar to move it there. On a phone, a bar of tabs appears at the top while you drag.
- **Tabs** with colours, update counts, tab rules and a menu (⋯ or right-click): check, rename, colour, tab rule, move, delete.
- **Tags** as coloured chips in the sidebar (click one to list that tag from every tab, *No tags* for untagged projects); `tag:name` and `no:tags` in the search box.
- **Auto-tag rules** (Settings > *Tag rules ...*): one rule per line, `Tags: words`. Rules tag every project you add; *Also tag every project that matches now* applies them to the whole list.
- **Details panel**: the new release, *Mark as seen*, release page, repository, release notes, tags, favourite, rename, tab, remove.
- **Import / Export** (merge or replace) in the same format as the Android app, light and dark themes, and a layout for phones.

<table>
  <tr>
    <td><img src="docs/screenshots/web-all.png" width="420" alt="All projects: the sidebar's All projects row and the All projects switch above the list are highlighted, and the list holds every project from every tab, each with its tab named next to its name"></td>
    <td><img src="docs/screenshots/web-drag.png" width="420" alt="Dragging PowerToys by its handle onto the Games tab in the sidebar: the tab has a dashed marigold outline, and a copy of the row follows the pointer"></td>
  </tr>
  <tr>
    <td align="center"><sub>All projects</sub></td>
    <td align="center"><sub>Drag onto a tab, or between rows to rearrange</sub></td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/web-settings.png" width="420" alt="The Settings dialog: Check for updates (an interval), Check daily at 07:00, check when the server starts, searches in every tab, topics as tags, the highlight colour, the token note, and the buttons About, Tag rules, Cancel and Save"></td>
    <td align="center"><img src="docs/screenshots/web-phone.png" width="200" alt="The web page on a phone: the Main tab with a menu button for the sidebar, Check for updates, the add box, the Main / All projects switch, search, filters and the list"></td>
  </tr>
  <tr>
    <td align="center"><sub>Settings: check daily at 7:00</sub></td>
    <td align="center"><sub>On a phone</sub></td>
  </tr>
</table>

**Run it:** pull `ghcr.io/are-gar/reporoost-server:latest` (published with every server release) and start it with the compose file in [server/README.md](server/README.md); updating is a pull and a recreate. Keep it on your LAN or VPN, or put an HTTPS reverse proxy in front.

Not in the server yet: star sync, the duplicates view and merging, picking tag colours, and renaming or deleting a tag in every project.

## 📱 RepoRoost for Android

The same list on your phone or gaming handheld. It works upright or sideways, and with Obtainium.

- **Welcome page** on the first start: sync with your RepoRoost server, or use the app on its own (change it later in Settings > *Server...*).
- **New releases** and **All projects** lead the tab band under the top bar, followed by your tabs. Tap one to show it, swipe the list sideways for the next tab, long-press a tab for its menu. Under *All projects*, each project names its tab, and a project you add goes to Main.
- **Tap a project** for its details sheet: the new release, *Mark as seen*, the release page and repository, **Add to Obtainium**, the release notes, its tags, and the rest of its actions.
- **Add to Obtainium**: if you use [Obtainium](https://github.com/ImranR98/Obtainium) to install apps from their releases, the big marigold button under a project's main actions hands it the repository. It shows only when Obtainium is installed; with a controller it is also in the hold-A menu.
- **Tap and hold a project to drag it.** A line shows where it will land; drop it on a tab to move it there.
- **Background checks** (hourly to daily) with a notification for new releases.
- **Server mode** (Settings > *Server...*): use the list of your RepoRoost server instead of the one on the phone. The server checks on its own schedule; the app shows and changes its list and notifies you about new releases. Disconnect to get the phone's own list back.
- **Share a link** from your browser to add a project. **Light, Dark and Black (OLED)** themes, or follow the system.
- **Landscape and handhelds** such as Retroid Pocket and AYN Odin: held sideways, the tabs sit in a sidebar beside the list and the details open from the right. It works with a **controller or D-pad**: A opens, B goes back, L1 / R1 switch tabs, X checks, Y searches, Start opens the menu, and holding A on a project moves it.
- *Import* a list exported from the server (or *Export* one), with tags, colours, rules and tabs. Merge or Replace.

<table>
  <tr>
    <td><img src="docs/screenshots/android-main.png" width="200" alt="RepoRoost on Android in light mode: a navy top bar with New releases, Main, Games and Self-hosted; projects with initials avatars, three with a new release tinted sky blue with a marigold stripe and the new version in a magenta badge"></td>
    <td><img src="docs/screenshots/android-drag.png" width="200" alt="Dragging ComfyUI: a small name pill follows the finger and a magenta line shows where it will land"></td>
    <td><img src="docs/screenshots/android-menu.png" width="200" alt="The details sheet of obs-studio: New release 32.1.2 to 33.0.3, Mark as seen, Release and Repo buttons, the release notes, its tags and actions"></td>
    <td><img src="docs/screenshots/android-black.png" width="200" alt="The Black (OLED) theme on the Games tab"></td>
  </tr>
  <tr>
    <td align="center"><sub>Tabs and updates</sub></td>
    <td align="center"><sub>Drag to rearrange</sub></td>
    <td align="center"><sub>Details sheet</sub></td>
    <td align="center"><sub>Black (OLED) theme</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td><img src="docs/screenshots/android-landscape.png" width="410" alt="RepoRoost held sideways on a handheld-sized screen: a navy sidebar with the rooster, Add, Check and menu buttons, then New releases, Main, Games, Self-hosted and New tab, and the status at the bottom; on the right the search bar and the Main tab's projects"></td>
    <td><img src="docs/screenshots/android-landscape-details.png" width="410" alt="The same landscape screen with obs-studio's details open from the right edge at full height"></td>
  </tr>
  <tr>
    <td align="center"><sub>Landscape, for handhelds like Retroid Pocket and AYN Odin (controller ready)</sub></td>
    <td align="center"><sub>Details from the side</sub></td>
  </tr>
</table>

To install, download `RepoRoost-Android-<version>.apk` from [Releases](https://github.com/are-gar/RepoRoost/releases) and open it on your phone (Android asks you to allow installs from that app once).

## 🐓 How checks work

- **With a token, GitHub projects are checked 50 at a time** through GitHub's GraphQL API: a list of 500 takes about ten requests instead of five hundred. Everything else is checked several projects at once.
- Every answer is remembered with its ETag. The next check asks "changed since?", and GitHub answers *Not modified* for free (no rate-limit cost), so checking an unchanged list costs almost nothing.
- Without a token, releases are read from GitHub's public feeds, and the API allows 60 calls an hour. If the rate limit runs out, the projects that were not reached are **checked automatically once it resets**.
- A deleted or private repository shows *Not found* and keeps its last known release; repositories renamed on GitHub are followed to their new address.
- Links from GitLab (including your own server, groups and subgroups), Codeberg, Gitea and Forgejo work like GitHub's. Only public repositories with official releases can be added.

RepoRoost only reads release information. It never downloads or installs anything (Add to Obtainium hands the link to Obtainium, which asks you first).

## 🐣 Tabs, tags and rules

- **Tabs** group projects (Games, Tools, Work...) with a colour each. New projects land in the built-in **Main** tab, or in the tab shown when you add them (from *All projects* or *New releases* they go to Main). Moving a project into a tab of yours takes it out of Main, so every project is in exactly one tab. *Check for updates* checks the tab shown (from *All projects* or *New releases*: everything).
- **Tab rules** move projects for you: give the Games tab the rule `Emulators, Games`, and any project in Main that gets one of those tags moves into Games.
- **Auto-tag rules**, one per line, `Tags: words`: words match whole words in any case, and `recomp*` matches the start of a word. Rules only ever add tags.

## 🪺 Your data

- The server keeps its list in `/data/projects.json` (the same format as the Android app's), the ETag cache in `/data/reporoost-cache.json` and the sign-in sessions in `/data/sessions`. Back up `/data`.
- The Android app keeps its own list in its private storage; *Export* and *Import* move a list between the app and the server, with tags, tag colours, auto-tag rules and tabs. The token never travels.
- **The GitHub token is optional.** On the server it is read from a secret file; on Android it is kept in the app's private storage. It is only sent to `github.com`. A read-only, public-repositories token is enough.
- Settings written by a newer version are kept as they are, and an older version opens such a file **read-only** instead of damaging it (`"min_version"` in the file, still `2.6.0` on the old numbering).

## 🐣 Building it yourself

You need [Rust](https://rustup.rs). `cargo test -p reporoost-core` runs the tests.

**Server:** `docker build -f server/Dockerfile -t reporoost-server:<version> .` from this folder, or `cargo build --release -p reporoost-server` without Docker. See [server/README.md](server/README.md).

**Android:** `build-android.bat` builds `dist\RepoRoost-Android-<version>.apk`, an installable app for Android 8.0 and newer. It needs Rust, a JDK 17+ and the Android SDK with build-tools, `platforms;android-34` and an NDK (no Gradle or Android Studio). The first build creates a signing key in `android\signing\`. **Keep a backup of that folder**: phones that have the app installed only accept updates signed with the same key. It is never committed.

See [RELEASING.md](RELEASING.md) for versions and releases.

## 🐥 Where things are

| Path | Contents |
|---|---|
| `core/src/lib.rs` | Core logic, crate `reporoost-core`: parsing, release lookup, update detection, import / export, sorting |
| `core/src/tags.rs`, `rules.rs`, `dupes.rs`, `tabs.rs` | Tags, auto-tag rules, duplicates and rename following, tabs and tab rules |
| `core/src/check.rs` | The check engine: GraphQL batches, parallel workers, resuming after the rate limit, schedule times (interval and daily) |
| `core/src/cache.rs`, `core/src/notes.rs` | The ETag cache (conditional requests); release notes as plain text |
| `core/src/tests.rs` | Unit tests for all of the above |
| `server/` | The web version for Docker, crate `reporoost-server`: web server, login, operations, checks and scheduler (`src/`), the web page (`web/`), `Dockerfile` |
| `android/rust`, `android/app`, `android/build.ps1` | The Android app: JNI bridge to the core, Java screens, APK build script (`build-android.bat` calls it) |
| `docs/` | The icon at full size (`icon.png`, 1024 px) and the README screenshots |
| `.github/workflows/ci.yml` | CI on every push: core tests, the server's Docker image, the Android APK |
| `tools/android-test.sh` | Emulator test and screenshot helpers (adb) |

## 🥚 License

MIT, see [LICENSE](LICENSE). Original work © santosasarno-code; RepoRoost changes © are-gar.
