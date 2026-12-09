// RepoRoost web UI. Talks to the server with POST /api/<op> (JSON); every text from the list is
// put on the page with textContent, never as HTML.
"use strict";

const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined && text !== null) e.textContent = text;
  return e;
};

// Tag pill colours, avatar colours and update highlight colours (light, dark): the same as the
// Android app's (MainActivity.java, Look.java).
const TAG_COLORS = [
  ["#a7e3b0", "#14532d"], ["#fbd38d", "#6b4000"], ["#a9cdf7", "#123f7a"], ["#cdb9f5", "#45247f"],
  ["#f6a8b4", "#7f1d2d"], ["#9ee0d6", "#0b4f48"], ["#fbbf94", "#7c3410"], ["#d1d5db", "#374151"],
  ["#f7e48a", "#5c4a00"], ["#f5b2dc", "#7a1650"], ["#b9bff5", "#2a2f80"], ["#dcc3a8", "#5a3818"],
];
const AVATAR_COLORS = ["#2b2f36", "#0f6cbd", "#5b3fa0", "#1f7a4d", "#a5144d", "#8a5a00", "#1d4f7a", "#6b3a2e"];
const UPDATE_LIGHT = [["#edf4fd", "#141a26"], ["#d8f5dd", "#141a26"], ["#fff3cd", "#141a26"], ["#dbeafe", "#141a26"], ["#d3f3ef", "#141a26"],
  ["#ebe3fb", "#141a26"], ["#fbe0ef", "#141a26"], ["#fde4d0", "#141a26"], ["#fbdcdf", "#141a26"], ["#e6e8eb", "#141a26"]];
const UPDATE_DARK = [["#1a2a44", "#d6e6ff"], ["#1e4a2c", "#c8f5d2"], ["#4d4210", "#ffe9a6"], ["#1d3b5e", "#cfe3ff"], ["#16484a", "#c4f1ec"],
  ["#3a2c5c", "#e2d6ff"], ["#57203f", "#ffd3ec"], ["#5a3214", "#ffd9bd"], ["#5a1f26", "#ffd0d6"], ["#3f4248", "#f0f1f3"]];
const SORTS = [["", "Updates first"], ["name", "Name"], ["repo", "Repository"], ["source", "Source"], ["published", "Published"],
  ["status", "Status"], ["tags", "Tags"], ["manual", "My order"]];

const hex = (n) => "#" + (n >>> 0).toString(16).padStart(6, "0");

function initials(name) {
  const words = name.split(/[^\p{L}\p{N}]+/u).filter((w) => w);
  let out;
  if (!words.length) out = "?";
  else if (words.length === 1) {
    const caps = [...words[0]].filter((c) => c !== c.toLowerCase());
    out = caps.length >= 2 ? caps.slice(0, 2).join("") : [...words[0]].slice(0, 2).join("");
  } else out = [...words[0]][0] + [...words[1]][0];
  return out.toUpperCase();
}

function avatarColor(name) {
  let h = 5381;
  for (const b of new TextEncoder().encode(name)) h = (Math.imul(h, 33) ^ b) >>> 0;
  return AVATAR_COLORS[h % AVATAR_COLORS.length];
}

function avatar(name, big) {
  const a = el("div", "avatar" + (big ? " big" : ""), initials(name));
  a.style.background = avatarColor(name);
  return a;
}

function pill(tag, slot, cls) {
  const p = el("span", cls || "pill", tag);
  const [bg, fg] = TAG_COLORS[slot % TAG_COLORS.length];
  p.style.background = bg;
  p.style.color = fg;
  return p;
}

const safeHref = (u) => (/^https?:\/\//i.test(u || "") ? u : null);

// ------------------------------------------------------------------ state
const state = {
  view: null,
  about: null,
  allNew: false,
  allTabs: false, // All projects: every tab, as a filter (the tab shown and where new projects go stay)
  query: "",
  tagsOnly: false,
  chip: null, // the tag chip that filters the list ("" = No tags)
  filter: "all",
  selected: null,
  notesFor: null,
  timer: null,
};

async function api(op, args) {
  let r;
  try {
    r = await fetch("/api/" + op, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-RepoRoost": "1" },
      body: JSON.stringify(args || {}),
      credentials: "same-origin",
    });
  } catch (e) {
    setStatus("The server cannot be reached. " + e.message);
    return { ok: false, message: "The server cannot be reached." };
  }
  if (r.status === 401) {
    location.href = "/login";
    return { ok: false };
  }
  const v = await r.json().catch(() => ({ ok: false, message: "Unexpected answer from the server." }));
  return v;
}

function setStatus(t) {
  $("status").textContent = t || "";
}

// ------------------------------------------------------------------ theme
function applyTheme() {
  const t = localStorage.getItem("rr-theme") || "system";
  const dark = t === "dark" || (t === "system" && matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.classList.toggle("dark", dark);
  $("themeBtn").textContent = { system: "Theme: system", light: "Theme: light", dark: "Theme: dark" }[t];
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => { applyTheme(); render(); });

// ------------------------------------------------------------------ loading
async function refresh() {
  const args = { query: state.query, filter: state.filter, allNew: state.allNew, allTabs: state.allTabs, tagsOnly: state.tagsOnly };
  const v = await api("view", args);
  if (!v.ok) {
    if (v.message) setStatus(v.message);
    return;
  }
  state.view = v;
  render();
  schedule();
}

function schedule() {
  clearTimeout(state.timer);
  const running = state.view && state.view.check && state.view.check.running;
  // fast while a check runs; otherwise now and then (scheduled checks, other devices)
  state.timer = setTimeout(() => (drag ? schedule() : refresh()), running ? 1200 : 60000);
}

// ------------------------------------------------------------------ rendering
function render() {
  const v = state.view;
  if (!v) return;
  const dark = document.documentElement.classList.contains("dark");
  const [ubg, ufg] = (dark ? UPDATE_DARK : UPDATE_LIGHT)[v.updateColor] || UPDATE_LIGHT[0];
  document.documentElement.style.setProperty("--update-bg", ubg);
  document.documentElement.style.setProperty("--update-fg", ufg);

  // sidebar: New releases, tabs, tags
  $("newRel").classList.toggle("active", state.allNew);
  $("newCount").textContent = v.allUpdates ? String(v.allUpdates) : "";
  $("allProj").classList.toggle("active", state.allTabs && state.chip === null);
  $("allCount").textContent = String(v.allTotal);
  const scoped = state.allTabs && !state.allNew && state.chip === null;
  $("scopeAll").setAttribute("aria-pressed", String(scoped));
  $("scopeTab").setAttribute("aria-pressed", String(!scoped && !state.allNew && state.chip === null));
  $("scopeTab").textContent = v.tab ? v.tab : "Main";
  const tabs = $("tabs");
  tabs.replaceChildren();
  for (const t of v.tabs) {
    const b = el("button", "side-row");
    b.classList.toggle("active", !state.allNew && !state.allTabs && state.chip === null && v.tab.toLowerCase() === t.name.toLowerCase());
    b.dataset.tab = t.name;
    const d = el("span", "dot");
    d.style.background = hex(t.rgb);
    const cnt = el("span", "cnt");
    if (t.updates) cnt.append(el("b", null, String(t.updates)));
    cnt.append(String(t.count));
    const more = el("span", "more", "⋯");
    more.title = "Tab menu";
    b.append(d, el("span", "lbl", t.label), cnt, more);
    b.addEventListener("click", (e) => {
      if (e.target === more) return tabMenu(t, e);
      selectTab(t.name);
    });
    b.addEventListener("contextmenu", (e) => { e.preventDefault(); tabMenu(t, e); });
    tabs.append(b);
  }
  const chips = $("tags");
  chips.replaceChildren();
  if (v.untagged) {
    const c = el("button", "chip notag");
    c.append("No tags", el("span", "n", String(v.untagged)));
    c.classList.toggle("on", state.chip === "");
    c.addEventListener("click", () => chooseChip(""));
    chips.append(c);
  }
  for (const [t, n, u, slot] of v.tags) {
    const c = pill(t, slot, "chip");
    c.append(el("span", "n", u ? `${u}/${n}` : String(n)));
    c.title = u ? `${t}: ${n} projects, ${u} with an update` : `${t}: ${n} projects`;
    c.classList.toggle("on", state.chip === t);
    c.addEventListener("click", () => chooseChip(t));
    chips.append(c);
  }
  $("lastSync").textContent = v.lastSync || "Not checked yet";

  // header
  const tabLabel = v.tab ? v.tab : "Main";
  let title = state.allNew ? "New releases" : state.chip === "" ? "No tags" : state.chip ? "Tag: " + state.chip : state.allTabs ? "All projects" : tabLabel;
  $("tabTitle").textContent = title;
  $("tabCount").textContent = state.allNew || state.chip !== null || ((state.query || state.filter !== "all") && state.allTabs)
    ? `${v.rows.length} shown`
    : `${v.total} projects${v.updates ? ", " + v.updates + " with an update" : ""}`;
  document.title = v.allUpdates ? `(${v.allUpdates}) RepoRoost` : "RepoRoost";
  $("sort").value = v.sortCol || "";

  // check button and progress
  const c = v.check || {};
  $("checkBtn").textContent = c.running ? "Stop" : "Check for updates";
  $("checkBtn").classList.toggle("primary", !c.running);
  $("progress").hidden = !c.running;
  if (c.running) {
    $("barFill").style.width = c.percent + "%";
    setStatus(c.text);
  } else {
    let s = v.status || "";
    if (!v.hasToken && !s) s = "No GitHub token on the server: checks use the release feeds and 60 API calls an hour.";
    if (v.readOnly) s = "Read-only: the list was saved by a newer version. " + s;
    setStatus(s);
  }
  $("markAll").hidden = !v.rows.some((r) => r.update);

  // the list
  const list = $("list");
  list.replaceChildren();
  for (const r of v.rows) list.append(rowEl(r));
  const empty = $("empty");
  empty.hidden = v.rows.length > 0;
  if (!v.rows.length) {
    empty.textContent = state.allNew ? "No new releases. Everything you follow is up to date."
      : state.query || state.chip !== null || state.filter !== "all" ? "Nothing matches."
      : "No projects here yet. Add one above, or import a list (Import in the sidebar).";
  }
  renderPanel();
}

function rowEl(r) {
  const li = el("li", "row");
  li.dataset.key = r.key;
  li.classList.toggle("update", r.update);
  li.classList.toggle("sel", state.selected === r.key);
  li.tabIndex = 0;
  const main = el("div", "r-main");
  const t = el("div", "r-title");
  if (r.favorite) t.append(el("span", "star", "★"));
  t.append(el("span", "t", r.title));
  if (r.otherTab) t.append(el("span", "other-tab", r.tabName));
  const sub = el("div", "r-sub", r.repo + (r.description ? " · " + r.description : ""));
  main.append(t, sub);
  if (r.tags.length) {
    const tg = el("div", "r-tags");
    for (const [tag, slot] of r.tags) tg.append(pill(tag, slot));
    main.append(tg);
  }
  const right = el("div", "r-right");
  if (r.update) {
    const b = el("span", "badge");
    if (r.seenTag) b.append(el("span", "old", r.seenTag + " → "));
    b.append(r.latestTag || r.release);
    right.append(b);
  } else if (r.kind === "error") {
    right.append(el("span", "err", r.status));
  } else {
    right.append(el("span", "ver", r.release));
  }
  if (r.published && r.published !== "-") right.append(el("span", "muted small", r.published));
  const grip = el("span", "grip", "⋮⋮");
  grip.title = "Drag to move it in the list, or onto a tab";
  grip.addEventListener("pointerdown", (e) => startDrag(e, r, li));
  grip.addEventListener("click", (e) => e.stopPropagation());
  li.append(grip, avatar(r.name), main, right);
  const open = () => select(r.key);
  li.addEventListener("click", open);
  li.addEventListener("keydown", (e) => { if (e.key === "Enter") open(); });
  return li;
}

function current() {
  return state.view && state.view.rows.find((r) => r.key === state.selected);
}

function renderPanel() {
  const r = current();
  const panel = $("panel");
  if (!r) {
    panel.hidden = true;
    return;
  }
  panel.hidden = false;
  const a = avatar(r.name, true);
  $("pAvatar").replaceWith(a);
  a.id = "pAvatar";
  $("pTitle").textContent = r.title;
  const repo = $("pRepo");
  repo.textContent = r.repo;
  repo.href = safeHref(r.repoUrl) || "#";
  $("pTab").textContent = "Tab: " + r.tabName;
  $("pDesc").textContent = r.description || "";
  const badge = $("pBadge");
  badge.replaceChildren();
  if (r.update) {
    const b = el("span", "badge");
    if (r.seenTag) b.append(el("span", "old", r.seenTag + " → "));
    b.append(r.latestTag || r.release);
    badge.append(b);
  }
  $("pRelease").textContent = r.release || "-";
  $("pPublished").textContent = r.published || "-";
  $("pChecked").textContent = r.checked || "-";
  $("pStatus").textContent = r.status || "-";
  $("pStatus").style.color = r.kind === "error" ? "var(--error)" : "";
  $("pSource").textContent = r.source || "-";
  $("pSeen").hidden = !r.update;
  const rel = safeHref(r.releaseUrl);
  $("pRelPage").hidden = !rel || !r.hasRelease;
  if (rel) $("pRelPage").href = rel;
  const rp = safeHref(r.repoUrl);
  $("pRepoPage").hidden = !rp;
  if (rp) $("pRepoPage").href = rp;
  const tags = $("pTags");
  tags.replaceChildren();
  for (const [tag, slot] of r.tags) tags.append(pill(tag, slot, "chip"));
  if (!r.tags.length) tags.append(el("span", "muted small", "No tags"));
  $("pFav").textContent = r.favorite ? "★ Favorite" : "☆ Add to favorites";
  const mv = $("pMove");
  mv.replaceChildren();
  for (const t of state.view.tabs) {
    const o = el("option", null, t.label);
    o.value = t.name;
    mv.append(o);
  }
  mv.value = r.tab || "";
  $("pNotesBtn").hidden = !r.hasRelease;
  if (state.notesFor !== r.key) {
    $("pNotes").hidden = true;
    $("pNotes").textContent = "";
  }
}

// ------------------------------------------------------------------ actions
function select(key) {
  state.selected = key;
  render();
}

async function selectTab(name) {
  state.allNew = false;
  state.allTabs = false;
  state.chip = null;
  state.tagsOnly = false;
  if (state.query && state.query.startsWith("tag:")) state.query = "";
  closeSide();
  await api("selectTab", { name });
  refresh();
}

function chooseChip(tag) {
  if (state.chip === tag) {
    state.chip = null;
    state.query = $("search").value = "";
    state.tagsOnly = false;
  } else {
    state.chip = tag;
    state.allNew = false;
    state.tagsOnly = true;
    state.query = tag === "" ? state.about.noTags : tag;
    $("search").value = "";
  }
  closeSide();
  refresh();
}

async function run(op, args, after) {
  const r = await api(op, args);
  if (r.message) setStatus(r.message);
  if (r.ok && after) after(r);
  await refresh();
  return r;
}

// ------------------------------------------------------------------ drag and drop
// The handle (⋮⋮) on a row: drag the project before or after another row (your own order, as on
// Android), or onto a tab in the sidebar (on phones: the bar of tabs that shows at the top) to move
// it there. Pointer events, so it works with a mouse, a pen and a finger alike.
let drag = null;

function startDrag(e, r, li) {
  if (e.button !== 0 || drag) return;
  e.preventDefault();
  const rect = li.getBoundingClientRect();
  const ghost = li.cloneNode(true);
  ghost.classList.add("ghost");
  // a narrower copy that follows the pointer (also sideways, onto the sidebar)
  ghost.style.width = Math.min(rect.width, 460) + "px";
  ghost.style.left = rect.left + "px";
  ghost.style.top = rect.top + "px";
  document.body.append(ghost);
  li.classList.add("lifted");
  document.body.classList.add("drag");
  drag = { key: r.key, tab: r.tab || "", li, ghost, dx: e.clientX - rect.left, dy: e.clientY - rect.top, target: null, pointer: e.pointerId };
  // phones: the tabs as drop targets (the sidebar is hidden)
  const bar = $("dropTabs");
  bar.replaceChildren();
  for (const t of state.view.tabs) {
    const b = el("button", null, "→ " + t.label);
    b.type = "button";
    b.dataset.tab = t.name;
    bar.append(b);
  }
  bar.hidden = false;
  addEventListener("pointermove", moveDrag);
  addEventListener("pointerup", dropDrag);
  addEventListener("pointercancel", cancelDrag);
  drag.timer = setInterval(autoScroll, 16);
}

function clearMarks() {
  document.querySelectorAll(".drop-before,.drop-after,.drop-on").forEach((x) => x.classList.remove("drop-before", "drop-after", "drop-on"));
}

function moveDrag(e) {
  if (!drag || e.pointerId !== drag.pointer) return;
  drag.ghost.style.top = e.clientY - drag.dy + "px";
  drag.ghost.style.left = e.clientX - drag.dx + "px";
  drag.y = e.clientY;
  clearMarks();
  drag.target = null;
  const under = document.elementFromPoint(e.clientX, e.clientY);
  const tab = under && under.closest("[data-tab]");
  if (tab) {
    tab.classList.add("drop-on");
    drag.target = { tab: tab.dataset.tab };
    return;
  }
  const row = under && under.closest(".list .row");
  if (row && row !== drag.li) {
    const rr = row.getBoundingClientRect();
    const after = e.clientY > rr.top + rr.height / 2;
    row.classList.add(after ? "drop-after" : "drop-before");
    drag.target = { key: row.dataset.key, after };
  }
}

// near the top or bottom of the list while dragging: scroll it
function autoScroll() {
  if (!drag || drag.y === undefined) return;
  const list = $("list");
  const r = list.getBoundingClientRect();
  const edge = 48;
  if (drag.y < r.top + edge) list.scrollTop -= Math.ceil((r.top + edge - drag.y) / 4);
  else if (drag.y > r.bottom - edge) list.scrollTop += Math.ceil((drag.y - (r.bottom - edge)) / 4);
}

function endDrag() {
  if (!drag) return;
  clearInterval(drag.timer);
  removeEventListener("pointermove", moveDrag);
  removeEventListener("pointerup", dropDrag);
  removeEventListener("pointercancel", cancelDrag);
  drag.ghost.remove();
  drag.li.classList.remove("lifted");
  document.body.classList.remove("drag");
  $("dropTabs").hidden = true;
  clearMarks();
  const d = drag;
  drag = null;
  return d;
}

function cancelDrag() { endDrag(); }

async function dropDrag(e) {
  if (!drag || e.pointerId !== drag.pointer) return;
  const d = endDrag();
  const t = d.target;
  if (!t) return;
  if (t.tab !== undefined) {
    if (t.tab.toLowerCase() === d.tab.toLowerCase()) return setStatus("It is already in that tab.");
    await run("moveToTab", { keys: d.key, name: t.tab });
  } else if (t.key) {
    await run("reorder", { key: d.key, target: t.key, after: t.after });
  }
}

// ------------------------------------------------------------------ dialogs
function dialog(title, build, buttons) {
  return new Promise((resolve) => {
    const d = $("dlg");
    $("dlgTitle").textContent = title;
    const body = $("dlgBody");
    body.replaceChildren();
    // a dialog that only shows text (confirmDlg) has no value: build returns nothing
    const get = (build && build(body)) || (() => null);
    const bar = $("dlgButtons");
    bar.replaceChildren();
    for (const [label, value, cls] of buttons) {
      const b = el("button", cls || "", label);
      b.type = "button";
      b.addEventListener("click", () => { d.close(); resolve(value === null ? null : { button: value, value: get() }); });
      bar.append(b);
    }
    d.onkeydown = (e) => {
      if (e.key === "Enter" && e.target.tagName === "INPUT") {
        e.preventDefault();
        const def = buttons.find((x) => x[2] === "primary");
        if (def) { d.close(); resolve({ button: def[1], value: get() }); }
      }
    };
    d.oncancel = () => resolve(null);
    d.showModal();
    const first = body.querySelector("input,textarea,select");
    if (first) first.focus();
  });
}

async function prompt(title, label, value, hint) {
  const r = await dialog(title, (b) => {
    const l = el("label", null, label);
    const i = el("input");
    i.type = "text";
    i.value = value || "";
    l.htmlFor = i.id = "dlgInput";
    b.append(l, i);
    if (hint) b.append(el("p", "muted small", hint));
    return () => i.value;
  }, [["Cancel", null], ["OK", "ok", "primary"]]);
  return r ? r.value : null;
}

async function confirmDlg(title, text, okLabel, danger) {
  const r = await dialog(title, (b) => { b.append(el("p", null, text)); }, [["Cancel", null], [okLabel || "OK", "ok", danger ? "primary danger" : "primary"]]);
  return !!r;
}

// ------------------------------------------------------------------ menus
function showMenu(items, e) {
  const m = $("menu");
  m.replaceChildren();
  for (const it of items) {
    if (it === "-") { m.append(el("hr")); continue; }
    const b = el("button", it.cls || "", it.label);
    b.addEventListener("click", () => { hideMenu(); it.run(); });
    m.append(b);
  }
  m.hidden = false;
  const x = Math.min(e.clientX, innerWidth - m.offsetWidth - 8);
  const y = Math.min(e.clientY, innerHeight - m.offsetHeight - 8);
  m.style.left = Math.max(8, x) + "px";
  m.style.top = Math.max(8, y) + "px";
  e.stopPropagation();
}
function hideMenu() { $("menu").hidden = true; }
document.addEventListener("click", (e) => { if (!$("menu").contains(e.target)) hideMenu(); });

function tabMenu(t, e) {
  const isMain = !t.name;
  const items = [{ label: isMain && state.view.tabs.length > 1 ? "Check this tab (Main)" : "Check this tab", run: () => startCheck({ tab: t.name }) }];
  if (isMain) {
    items.push({ label: "Check all projects (every tab)", run: () => startCheck({ all: true }) });
  } else {
    items.push("-",
      { label: "Rename ...", run: async () => {
        const n = await prompt("Rename tab", "New name", t.name);
        if (n && n.trim() && n !== t.name) run("renameTab", { name: t.name, new: n.trim() });
      } },
      { label: "Colour ...", run: () => tabColor(t) },
      { label: "Tab rule ...", run: async () => {
        const n = await prompt("Tab rule", `Projects in Main with any of these tags move into ${t.name} (comma separated; empty = no rule)`, t.rule || "",
          "Applies now and whenever a project gets one of these tags.");
        if (n !== null) run("setTabTags", { name: t.name, text: n });
      } },
      { label: "Move up", run: () => run("shiftTab", { name: t.name, delta: -1 }) },
      { label: "Move down", run: () => run("shiftTab", { name: t.name, delta: 1 }) },
      "-",
      { label: "Delete tab ...", cls: "danger", run: async () => {
        if (await confirmDlg("Delete tab", `Delete the tab ${t.name}? Its ${t.count} project(s) go back to Main; nothing is removed from the list.`, "Delete", true))
          run("deleteTab", { name: t.name });
      } });
  }
  showMenu(items, e);
}

async function tabColor(t) {
  let pick = t.color;
  const r = await dialog(`Colour of ${t.name}`, (b) => {
    const s = el("div", "swatches");
    state.about.tabColors.forEach((c, i) => {
      const w = el("button", "swatch" + (i === pick ? " on" : ""));
      w.type = "button";
      w.title = state.about.tagColorNames[i];
      w.style.background = hex(c);
      w.addEventListener("click", () => { pick = i; s.querySelectorAll(".swatch").forEach((x, j) => x.classList.toggle("on", j === i)); });
      s.append(w);
    });
    b.append(s);
    return () => pick;
  }, [["Cancel", null], ["Save", "ok", "primary"]]);
  if (r) run("tabColor", { name: t.name, color: r.value });
}

// ------------------------------------------------------------------ check
async function startCheck(args) {
  const r = await api("check", args || {});
  if (!r.ok && r.message) setStatus(r.message);
  refresh();
}

// ------------------------------------------------------------------ settings, import
async function settings() {
  const s = await api("getSettings");
  if (!s.ok) return setStatus(s.message);
  const r = await dialog("Settings", (b) => {
    const row = (label, input) => { const l = el("label", null, label); input.id = "set" + label.replace(/\W/g, ""); l.htmlFor = input.id; b.append(l, input); return input; };
    const check = (label, on) => { const w = el("label", "check"); const i = el("input"); i.type = "checkbox"; i.checked = on; w.append(i, label); b.append(w); return i; };
    const every = el("select");
    for (const [h, t] of s.intervals) { const o = el("option", null, t); o.value = h; every.append(o); }
    every.value = s.checkEvery;
    row("Check for updates", every);
    const at = el("input");
    at.type = "text";
    at.value = s.checkAt || "";
    at.placeholder = "e.g. 07:00 or 07:00, 19:30";
    at.autocomplete = "off";
    row("Check daily at (24-hour times, server time; empty = off)", at);
    const launch = check("Check when the server starts", s.checkOnLaunch);
    const wide = check("A search or filter looks in every tab", s.searchAllTabs);
    const topics = check("New projects get their GitHub topics as tags", s.topicsAsTags);
    const color = el("select");
    s.updateColorNames.forEach((n, i) => { const o = el("option", null, n); o.value = i; color.append(o); });
    color.value = s.updateColor;
    row("Highlight of projects with an update", color);
    b.append(el("p", "muted small", s.hasToken
      ? "GitHub token: set on the server (checks use GraphQL, 5,000 API calls an hour)."
      : "GitHub token: none. Put one in the server's github_token secret file and restart the container for faster checks."));
    b.append(el("p", "muted small", "Auto-tag rules: " + (s.rules ? s.rules.split("\n").length : "none") + ". Tag rules ... edits them."));
    return () => ({ checkEvery: +every.value, checkAt: at.value, checkOnLaunch: launch.checked, searchAllTabs: wide.checked, topicsAsTags: topics.checked, updateColor: +color.value });
  }, [["About", "about"], ["Tag rules ...", "rules"], ["Cancel", null], ["Save", "ok", "primary"]]);
  if (!r) return;
  if (r.button === "about") return about();
  if (r.button === "rules") return tagRules(s.rules);
  const res = await run("setSettings", r.value);
  if (!res.ok) settings(); // a time that could not be read: the message is on the status line
}

async function tagRules(text) {
  const r = await dialog("Auto-tag rules", (b) => {
    b.append(el("p", "muted small", "One rule per line:  Tags: words.  A project whose name, description or topics contain one of the words gets the tags. A word ending in * matches its start (recomp* = recompiled, recompilation). Lines starting with # are ignored."));
    const t = el("textarea");
    t.value = text || "";
    t.rows = 10;
    t.placeholder = "Port, Games: recomp*, native port\nEmulator: emulator, emulation";
    t.spellcheck = false;
    b.append(t);
    const w = el("label", "check");
    const all = el("input");
    all.type = "checkbox";
    w.append(all, "Also tag every project in the list that matches now");
    b.append(w);
    return () => ({ text: t.value, applyAll: all.checked });
  }, [["Cancel", null], ["Save", "ok", "primary"]]);
  if (!r) return;
  const res = await run("setRules", r.value);
  if (!res.ok) tagRules(r.value.text);
}

async function about() {
  const a = state.about;
  await dialog("About", (b) => {
    b.append(el("p", null, `${a.name} server ${a.version} (core ${a.coreVersion})`));
    b.append(el("p", "muted", "Tracks new releases of the projects you follow on GitHub, GitLab, Codeberg, Gitea, Forgejo and self-hosted servers. The same list format as the Android app (which can also connect to this server)."));
    const l = el("a", null, a.url);
    l.href = a.url; l.target = "_blank"; l.rel = "noopener noreferrer";
    b.append(l);
  }, [["Close", "ok", "primary"]]);
}

async function importFile(file) {
  if (!file) return;
  const text = await file.text();
  const p = await api("import", { text, mode: "preview" });
  if (!p.ok) return setStatus(p.message);
  const r = await dialog("Import", (b) => {
    b.append(el("p", null, `${file.name} holds ${p.projects} project(s)` + (p.tabs ? `, ${p.tabs} tab(s)` : "") + (p.rules ? `, ${p.rules} auto-tag rule(s)` : "") + "."));
    if (p.skipped) b.append(el("p", "muted small", `${p.skipped} invalid or duplicate entries will be skipped.`));
    b.append(el("p", "muted small", "Merge adds the new projects, tags, tabs and rules to this list. Replace uses the file's list instead of this one."));
  }, [["Cancel", null], ["Replace", "replace", "danger"], ["Merge", "merge", "primary"]]);
  if (!r) return;
  if (r.button === "replace" && !(await confirmDlg("Replace the list", "Replace every project on the server with the file's list? Export first if you want to keep the current one.", "Replace", true))) return;
  run("import", { text, mode: r.button });
}

// ------------------------------------------------------------------ side drawer (phones)
function openSide() { $("side").classList.add("open"); $("scrim").hidden = false; }
function closeSide() { $("side").classList.remove("open"); $("scrim").hidden = true; }

// ------------------------------------------------------------------ wiring
function wire() {
  $("menuBtn").addEventListener("click", openSide);
  $("scrim").addEventListener("click", closeSide);
  $("newRel").addEventListener("click", () => { state.allNew = !state.allNew; state.allTabs = false; state.chip = null; state.tagsOnly = false; closeSide(); refresh(); });
  const showAll = (on) => {
    state.allTabs = on;
    state.allNew = false;
    if (state.chip !== null) { state.chip = null; state.tagsOnly = false; state.query = $("search").value; }
    closeSide();
    refresh();
  };
  $("allProj").addEventListener("click", () => showAll(!(state.allTabs && state.chip === null)));
  $("scopeAll").addEventListener("click", () => showAll(true));
  $("scopeTab").addEventListener("click", () => showAll(false));
  $("addTab").addEventListener("click", async () => {
    const n = await prompt("New tab", "Name", "");
    if (n && n.trim()) run("addTab", { name: n.trim() }, (r) => api("selectTab", { name: r.name }));
  });
  $("addForm").addEventListener("submit", async (e) => {
    e.preventDefault();
    const text = $("addInput").value.trim();
    if (!text) return;
    $("addInput").disabled = true;
    setStatus("Adding " + text + " ...");
    // from All projects or New releases a new project goes to Main (its tab rule may move it on)
    const r = await run("add", { text, toMain: state.allTabs || state.allNew });
    $("addInput").disabled = false;
    if (r.ok) $("addInput").value = "";
    $("addInput").focus();
  });
  $("checkBtn").addEventListener("click", () => {
    if (state.view && state.view.check && state.view.check.running) run("stop");
    else startCheck(state.allNew || state.allTabs ? { all: true } : {});
  });
  let typing;
  $("search").addEventListener("input", () => {
    clearTimeout(typing);
    typing = setTimeout(() => {
      state.query = $("search").value;
      state.chip = null;
      state.tagsOnly = false;
      refresh();
    }, 200);
  });
  const f = $("filter");
  for (const [v, t] of state.about.filters) { const o = el("option", null, t); o.value = v; f.append(o); }
  f.addEventListener("change", () => { state.filter = f.value; refresh(); });
  const so = $("sort");
  for (const [v, t] of SORTS) { const o = el("option", null, t); o.value = v; so.append(o); }
  so.addEventListener("change", () => run("setSettings", { sortCol: so.value, sortAsc: !(so.value === "published"), quiet: true }));
  $("markAll").addEventListener("click", async () => {
    const keys = state.view.rows.filter((r) => r.update).map((r) => r.key);
    if (keys.length && (await confirmDlg("Mark all as seen", `Mark the ${keys.length} update(s) shown here as seen?`, "Mark as seen")))
      run("markSeen", { keys: keys.join("\n") });
  });
  $("importBtn").addEventListener("click", () => { $("importFile").value = ""; $("importFile").click(); });
  $("importFile").addEventListener("change", (e) => importFile(e.target.files[0]));
  $("settingsBtn").addEventListener("click", settings);
  $("themeBtn").addEventListener("click", () => {
    const order = ["system", "light", "dark"];
    const t = localStorage.getItem("rr-theme") || "system";
    localStorage.setItem("rr-theme", order[(order.indexOf(t) + 1) % 3]);
    applyTheme();
    render();
  });

  // details panel
  $("panelClose").addEventListener("click", () => { state.selected = null; render(); });
  $("pSeen").addEventListener("click", () => run("markSeen", { keys: state.selected }));
  $("pFav").addEventListener("click", () => run("favorite", { key: state.selected }));
  $("pEditTags").addEventListener("click", async () => {
    const r = current();
    const t = await prompt("Edit tags", "Tags (comma separated)", r.tags.map((x) => x[0]).join(", "));
    if (t !== null) run("setTags", { key: r.key, text: t });
  });
  $("pRename").addEventListener("click", async () => {
    const r = current();
    const t = await prompt("Rename", "Name shown in the list (empty = the repository's own name)", r.customName || r.title);
    if (t !== null) run("rename", { key: r.key, text: t });
  });
  $("pMove").addEventListener("change", (e) => run("moveToTab", { keys: state.selected, name: e.target.value }));
  $("pRemove").addEventListener("click", async () => {
    const r = current();
    if (await confirmDlg("Remove", `Remove ${r.title} from the list?`, "Remove", true)) {
      const res = await run("remove", { key: r.key });
      if (res.ok) { state.selected = null; render(); }
    }
  });
  $("pNotesBtn").addEventListener("click", async () => {
    const key = state.selected;
    const box = $("pNotes");
    box.hidden = false;
    box.textContent = "Reading the release notes ...";
    state.notesFor = key;
    const n = await api("notes", { key });
    if (state.selected !== key) return;
    box.textContent = n.ok ? (n.title ? n.title + "\n\n" : "") + (n.text || "(no release notes)") : n.message;
  });

  document.addEventListener("keydown", (e) => {
    if (e.key === "/" && document.activeElement.tagName !== "INPUT" && !$("dlg").open) { e.preventDefault(); $("search").focus(); }
    if (e.key === "Escape" && drag) { endDrag(false); return; }
    if (e.key === "Escape" && !$("dlg").open) { hideMenu(); if (state.selected) { state.selected = null; render(); } closeSide(); }
  });
  document.addEventListener("visibilitychange", () => { if (!document.hidden) refresh(); });
}

(async function start() {
  applyTheme();
  state.about = await api("about");
  if (!state.about.ok) return;
  wire();
  refresh();
})();
