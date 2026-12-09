# Releasing

RepoRoost has two front ends, each with **its own version**:

| What | Version in | Changelog section | Git tag |
|---|---|---|---|
| Android app | `android/rust/Cargo.toml` (the APK's version name; its version code is made from it) | `## [Android X.Y.Z]` | `android-vX.Y.Z` |
| Server (Docker) | `server/Cargo.toml` | `## [Server X.Y.Z]` | `server-vX.Y.Z` |
| Core library | `[workspace.package]` in `Cargo.toml` (shown as "core" in About) | mentioned in the others | none |

After changing a version, run `cargo build` once (and `cargo check -p reporoost-android`) so `Cargo.lock`
picks it up, and commit `Cargo.lock` too: the builds use `--locked`.

## Android

1. Bump the version, add an `## [Android X.Y.Z]` section to `CHANGELOG.md`, commit.
2. Run `build-android.bat`. Output: `dist\RepoRoost-Android-X.Y.Z.apk` and its `.sha256`.
3. Tag `android-vX.Y.Z` and publish a GitHub release with the APK and its `.sha256` attached.

The APK is signed with the key in `android\signing\` (created by the first build, never committed). **Keep a backup of that folder**: an update signed with another key will not install over the app already on a phone.

## Server

1. Bump the version, add a `## [Server X.Y.Z]` section to `CHANGELOG.md`, commit.
2. Build the image from the repository root: `docker build -f server/Dockerfile -t reporoost-server:X.Y.Z .`
3. Deploy: change the image tag in the compose file and `docker compose up -d`. `/data` keeps the list, the cache and the sessions across updates.

There is no registry: the image is built where it runs (or built once and moved with `docker save` / `docker load`).

## Troubleshooting

| Message | Fix |
|---|---|
| `cargo not found` | Install Rust from https://rustup.rs, then open a new window |
| `the lock file needs to be updated` | Run `cargo build` once (without `--locked`) and commit `Cargo.lock` |
| APK does not install over the old one | It was signed with a different key: build with the backed-up `android\signing\` |
