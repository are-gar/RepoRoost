# RepoRoost server (Docker)

RepoRoost as a self-hosted web app: the same list format and the same core (`reporoost-core`) as
the Android app, with a browser UI for PC and phone and checks that run on the server.

**Features (0.1.0 to 0.3.0):** list, New releases, All projects (every tab, as a filter), tabs
(add, rename, colour, order, tab rules, delete), tag chips and No tags, search (`tag:name`,
`no:tags`), filters, sorting, drag and drop (rearrange, or drop on a tab), add by URL or
`owner/repo` (GitHub, GitLab, Codeberg, Gitea, Forgejo), Check for updates / Stop with progress,
Mark as seen, release notes, tags, rename, favourites, move to tab, remove, auto-tag rules,
Import (merge / replace) and Export, settings, light / dark theme. Checks: GraphQL batches with a
token, parallel requests, ETag cache, resume after the rate limit, and on a schedule: *Check daily
at* (for example `07:00`, or several times), *Check for updates every ...* hours, and Check on
launch.

Not yet: star sync, duplicate merging, picking tag colours, renaming a tag everywhere,
notifications from the server itself (the Android app's server mode notifies).

**Android app (1.6.0+):** Settings > Server... connects the app to this server (address and password);
it then shows and changes the server's list. It signs in with `POST /api/login` and sends the session
as `Authorization: Bearer`. Sessions in use renew themselves.

## Get the image

Each `server-vX.Y.Z` release is published to GitHub Container Registry:

```sh
docker pull ghcr.io/are-gar/reporoost-server:latest     # or a pinned version, e.g. :0.3.0
```

Tags: `X.Y.Z`, `X.Y` and `latest` (linux/amd64). To update, pull and recreate:
`docker compose pull && docker compose up -d` (in Dockhand: Redeploy the stack with *Re-pull images*).

Or build it yourself from the repository root (the server needs `core/`):

```sh
docker build -f server/Dockerfile -t reporoost-server:0.3.0 .
```

Locally without Docker: `cargo build --release -p reporoost-server`.

## Run

```yaml
services:
  reporoost:
    image: ghcr.io/are-gar/reporoost-server:latest   # or :0.3.0 to pin
    container_name: reporoost
    restart: unless-stopped
    ports:
      - "7878:8080"              # LAN / VPN only - do not expose it to the internet
    environment:
      - TZ=Europe/Berlin         # local time: timestamps and "Check daily at"
    volumes:
      - ./data:/data             # owned by UID 1000
    secrets:
      - reporoost_password
      - github_token
    read_only: true
    cap_drop: [ALL]
    security_opt:
      - no-new-privileges:true
secrets:
  reporoost_password:
    file: ./secrets/reporoost_password   # one line, at least 8 characters
  github_token:
    file: ./secrets/github_token         # optional: a GitHub token, one line (empty file = none)
```

* The server refuses to start without a password of at least 8 characters.
* Sessions are random cookies (HttpOnly, SameSite=Strict) valid for 30 days, kept in
  `/data/sessions`. Five wrong passwords lock the login for a minute. The page is plain HTTP:
  keep it on your LAN or VPN, or put an HTTPS reverse proxy in front of it.
* The token is only read from its file. It is never sent to the browser, never written to
  `projects.json` and never exported. A list copied from Windows has its DPAPI-encrypted token
  (`token_protected`) dropped, since only that Windows account could read it.
* `/data/projects.json` is the same format as the other apps; to start from an existing list, put
  a copy there before the first start, or use Import in the web UI.
* `GET /healthz` answers `ok` (no login needed); the image's HEALTHCHECK uses `--health`.

Environment variables: `REPOROOST_DATA` (/data), `REPOROOST_LISTEN` (0.0.0.0:8080),
`REPOROOST_PASSWORD_FILE` (/run/secrets/reporoost_password), `REPOROOST_TOKEN_FILE`
(/run/secrets/github_token), `TZ`.

## Code

| File | What it holds |
| --- | --- |
| `src/main.rs` | HTTP server (tiny_http, a thread per request), login and sessions, routes, security headers |
| `src/ops.rs` | The list in memory and the operations (`POST /api/<op>`), ported from the Android bridge |
| `src/checker.rs` | Checks (core `run_check`), progress, the scheduler and resume after the rate limit |
| `src/net.rs` | `Net` with ureq + rustls through the ETag cache |
| `web/` | `index.html`, `login.html`, `app.js`, `app.css`, icons (embedded in the binary) |

The web UI calls `POST /api/<op>` with a JSON body and the header `X-RepoRoost: 1` (a cross-site
form cannot send it). Every text from the list is shown with `textContent`.
