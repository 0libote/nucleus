let live;
const $ = (selector) => document.querySelector(selector);
const el = (tag, text, cls) => {
  const node = document.createElement(tag);
  if (text != null) node.textContent = text;
  if (cls) node.className = cls;
  return node;
};
function button(text, action, cls) {
  const node = el("button", text, cls);
  node.type = "button";
  node.onclick = action;
  return node;
}
const paths = {
  earlier: "M12 20V4m-7 7 7-7 7 7",
  later: "M12 4v16m-7-7 7 7 7-7",
  plus: "M5 12h14M12 5v14",
  grid: "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
  lines: "M3 5h18M3 12h18M3 19h18",
  more: "M4 12h.3M12 12h.3M20 12h.3",
  moon: "M20.6 14.2A9 9 0 0 1 9.8 3.4 9 9 0 1 0 20.6 14.2Z",
  check: "M5 12l4 4L19 6",
  sun: "M17 12a5 5 0 1 1-10 0 5 5 0 0 1 10 0M12 1v2m0 18v2M1 12h2m18 0h2M4 4l2 2m12 12 2 2M4 20l2-2M18 6l2-2",
  close: "M6 6l12 12M6 18 18 6",
  copy: "M8 8h13v13H8zM4 16H3V3h13v1",
  spark:
    "M10 3Q10 12 1 13Q10 13 10 22Q11 13 19 13Q11 12 10 3ZM19 1v7M15.5 4.5h7",

  server: "M3 3h18v7H3zM3 14h18v7H3zM7 6v1M7 17v1",
  play: "M6 3l15 9-15 9z",
  code: "M7 6l-6 6 6 6M17 6l6 6-6 6M14 3l-4 18",
  home: "M2 11l10-9 10 9M5 9v12h14V9",
  globe:
    "M2 12h20M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M12 2q-9 10 0 20 9-10 0-20",
  folder: "M2 5h8l2 3h10v12H2z",
  arrow: "M6 18L18 6M6 6h12v12",
  layers: "M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5",
  boxes: "M3 12h8v8H3zM13 12h8v8h-8zM8 2h8v8H8z",
  pulse: "M1 12h6l3-9 4 18 3-9h6",
  shield: "M12 2l9 4v5q0 7-9 11-9-4-9-11V6zM8 12l3 3 5-6",
  cloud: "M6 19a5 5 0 0 1-1-10 7 7 0 0 1 14 1 4.5 4.5 0 0 1-1 9z",
  download: "M12 2v14m-6-6 6 6 6-6M3 16v5h18v-5",
  search: "M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0zm-2 5 6 6",
  printer: "M6 8V3h12v5M6 17H2V8h20v9h-4M6 14h12v7H6z",
  book: "M12 6Q7 3 2 4v15q5-1 10 2 5-3 10-2V4q-5-1-10 2v15",
  lock: "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3M12 15v2",
  key: "M14 12a6 6 0 1 0-2-2L3 19v2h4v-3h3v-2zM17 7h.2",
  wifi: "M2 8q10-9 20 0M5 12q7-6 14 0M8 16q4-4 8 0M12 20h.1",
  network: "M9 3h6v6H9zM3 16h6v5H3zM15 16h6v5h-6zM12 9v4M6 16v-3h12v3",
  database:
    "M3 6a9 3.5 0 1 0 18 0 9 3.5 0 1 0-18 0v12a9 3.5 0 0 0 18 0V6M3 12a9 3.5 0 0 0 18 0",
  drive: "M2 14l4-10h12l4 10v6H2zM2 14h20M6 17h.2M10 17h.2",
  terminal: "M3 4h18v16H3zM7 9l3 3-3 3M13 15h4",
  monitor: "M2 4h20v13H2zM12 17v4M8 21h8",
  chart: "M3 3v18h18M8 16v-5M13 16V5M18 16V9",
  camera: "M2 7h5l2-3h6l2 3h5v13H2zM16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
  music:
    "M9 17V5l11-2v12M9 17a3.5 3 0 1 1-7 0 3.5 3 0 1 1 7 0M20 15a3.5 3 0 1 1-7 0 3.5 3 0 1 1 7 0",
  film: "M2 4h20v16H2zM6 4v16M18 4v16M2 9h4m12 0h4M2 15h4m12 0h4",
  mail: "M2 5h20v14H2zM2 6l10 8L22 6",
  chat: "M3 4h18v14H9l-6 4zM7 9h10M7 13h6",
  calendar: "M3 5h18v16H3zM7 3v4M17 3v4M3 10h18M8 15h2",
  light: "M9 17c0-4-4-4-4-8a7 7 0 1 1 14 0c0 4-4 4-4 8zM10 21h4",
  bolt: "M14 2L4 14h7l-1 8 10-13h-7z",
  pencil: "M5 15L17 3l4 4L9 19l-5 1z",
};
function icon(key) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  for (const [name, value] of Object.entries({
    width: 19,
    height: 19,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    "stroke-width": 1.7,
    "aria-hidden": true,
  }))
    svg.setAttribute(name, value);
  svg.setAttribute("stroke-linecap", "round");
  svg.setAttribute("stroke-linejoin", "round");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", paths[key]);
  svg.append(path);
  return svg;
}
const pack = {
  server: ["slate", "host rack nas"],
  layers: ["amber", "proxmox virtual machine vm stack"],
  boxes: ["blue", "docker containers dockhand"],
  network: ["blue", "router lan dns switch"],
  wifi: ["mint", "wireless internet access point"],
  globe: ["blue", "web internet browser"],
  shield: ["mint", "adguard home security firewall dns pi-hole"],
  lock: ["violet", "passwords vault bitwarden security"],
  key: ["amber", "login auth ssh"],
  pulse: ["mint", "uptime kuma health monitoring"],
  chart: ["rose", "stats metrics grafana analytics"],
  database: ["violet", "sql storage"],
  drive: ["slate", "disk nas backup storage"],
  cloud: ["blue", "nextcloud sync backup"],
  folder: ["amber", "files printroom"],
  download: ["blue", "torrent qbittorrent"],
  home: ["blue", "assistant automation"],
  light: ["amber", "bulb lighting hue"],
  bolt: ["amber", "energy power electricity"],
  camera: ["rose", "photos immich surveillance"],
  play: ["violet", "jellyfin plex media video"],
  film: ["rose", "movies tv radarr sonarr"],
  music: ["violet", "audio songs spotify"],
  book: ["violet", "library obsidian wiki reading"],
  search: ["amber", "prowlarr index"],
  printer: ["rose", "print epson"],
  monitor: ["slate", "computer desktop screen"],
  terminal: ["slate", "shell console command"],
  code: ["violet", "github git development"],
  mail: ["blue", "email inbox"],
  chat: ["mint", "messages matrix"],
  calendar: ["rose", "events schedule"],
};
const symbols = [
  [/proxmox/i, "layers", "amber"],
  [/docker|dockhand/i, "boxes", "blue"],
  [/kuma|uptime/i, "pulse", "mint"],
  [/adguard|security/i, "shield", "mint"],
  [/cloud/i, "cloud", "amber"],
  [/jellyfin|plex/i, "play", "violet"],
  [/torrent|download/i, "download", "blue"],
  [/prowlarr|search/i, "search", "amber"],
  [/printroom/i, "folder", "rose"],
  [/holyarr/i, "layers", "violet"],
  [/print|epson/i, "printer", "rose"],
  [/assistant/i, "home", "blue"],
  [/code|github/i, "code", "violet"],
  [/obsidian|library/i, "book", "violet"],
];
function automaticIcon(link, group) {
  const [, key, tone] = symbols.find(([pattern]) =>
    pattern.test(link.name),
  ) ?? [null, group.icon, "slate"];
  return { key, tone };
}
function badgeMark(key) {
  const mark = el("span", null, "badge " + key);
  mark.append(icon(key));
  return mark;
}
function badge(link, group, parent) {
  const { key, tone } = link.icon
    ? { key: link.icon, tone: pack[link.icon][0] }
    : automaticIcon(link, group);
  parent.classList.add(tone);
  return badgeMark(key);
}

async function api(path, method = "GET", value) {
  const res = await fetch(path, {
    method,
    headers: value === undefined ? {} : { "Content-Type": "application/json" },
    body: JSON.stringify(value),
  });
  if (!res.ok) throw Error(await res.text());
  if (res.status !== 204) return res.json();
}
const state = { editing: false };
let editor;
async function edit(action) {
  try {
    if (!editor) {
      const { createEditor } = await import("./editor.js");
      editor ??= createEditor({
        state,
        $,
        el,
        button,
        tool,
        pack,
        automaticIcon,
        badgeMark,
        present,
        notify,
        clearNotice,
        api,
        render,
      });
    }
    await action(editor);
  } catch (error) {
    $("#error").textContent =
      "Could not open dashboard tools. " + error.message;
  }
}
const agent = () => edit((editor) => editor.agent());
const importBoard = () => edit((editor) => editor.importBoard());
const review = () => edit((editor) => editor.review());
const editLink = (group, link) =>
  edit((editor) => editor.editLink(group, link));
const search = el("input");
search.type = "search";
search.placeholder = "Find a service…";
search.setAttribute("aria-label", "Find a service");
search.oninput = filterGroups;
$("#finder").append(icon("search"), search, el("kbd", "/"));
document.addEventListener("keydown", (event) => {
  if (
    state.editing ||
    modal.open ||
    sheet.open ||
    !state.board ||
    event.altKey ||
    event.ctrlKey ||
    event.metaKey
  )
    return;
  if (event.key === "/" && event.target !== search) {
    event.preventDefault();
    openSearch();
  } else if (
    event.key === "Enter" &&
    event.target === search &&
    search.value.trim()
  ) {
    $("#groups .row:not([hidden]) a")?.click();
  }
});
const modal = $("dialog");
const sheet = $("#sheet"),
  dock = $("#dock"),
  finder = $("#finder");
const toast = el("div");
toast.id = "toast";
toast.setAttribute("role", "status");
toast.setAttribute("aria-live", "polite");
toast.setAttribute("aria-atomic", "true");
document.body.append(toast);
let toastTimer;
function notify(message) {
  clearTimeout(toastTimer);
  toast.textContent = message;
  toastTimer = setTimeout(() => {
    toast.textContent = "";
  }, 3000);
}
function clearNotice() {
  clearTimeout(toastTimer);
  toast.textContent = "";
}
const uptime = $(".uptime-link");
let activity = false;
let compact = localStorage.nucleusLayout === "list";
const dark = matchMedia("(prefers-color-scheme: dark)");
function storedTheme() {
  const value = localStorage.nucleusTheme;
  return value === "light" || value === "dark" ? value : null;
}
function theme() {
  document.documentElement.dataset.theme =
    storedTheme() ?? (dark.matches ? "dark" : "light");
}
function applyTheme(value) {
  if (value) localStorage.nucleusTheme = value;
  else localStorage.removeItem("nucleusTheme");
  theme();
  render();
}
theme();
function syncTheme() {
  theme();
  if (state.board) render();
}
dark.onchange = syncTheme;
window.addEventListener("storage", (e) => {
  if (e.key === "nucleusTheme") syncTheme();
});
function tool(label, key, action) {
  const b = button("", action, "tool");
  b.classList.add(key);
  b.title = label;
  b.setAttribute("aria-label", label);
  b.append(icon(key));
  return b;
}
function openSearch() {
  finder.hidden = false;
  search.focus();
  search.select();
}
function clearSearch() {
  finder.hidden = true;
  search.value = "";
  filterGroups();
}
finder.append(tool("Close search", "close", clearSearch));
search.onkeydown = (e) => {
  if (e.key === "Escape") {
    e.preventDefault();
    clearSearch();
  }
};
function present(title, actions, link, group) {
  clearNotice();
  const close = tool("Close", "close", () => sheet.close());
  const h = el("h2", title);
  h.id = "sheet-title";
  sheet.className = "";
  sheet.replaceChildren(close);
  if (link) sheet.append(badge(link, group, sheet));
  sheet.append(h);
  if (link && readings[link.url])
    sheet.append(live.metrics(readings[link.url]));
  const list = el("div", null, "choices");
  for (const [name, key, action, active] of actions) {
    const b = button(name, () => {
      sheet.close();
      action();
    });
    b.prepend(icon(key));
    if (active !== undefined) b.setAttribute("aria-pressed", String(active));
    if (active) {
      const check = icon("check");
      check.classList.add("check");
      b.append(check);
    }
    list.append(b);
  }
  sheet.append(list);
  if (!sheet.open) sheet.showModal();
}
let startY;
sheet.addEventListener(
  "touchstart",
  (e) => {
    startY =
      e.touches.length === 1 &&
      e.touches[0].clientY - sheet.getBoundingClientRect().top < 90
        ? e.touches[0].clientY
        : undefined;
  },
  { passive: true },
);
sheet.addEventListener("touchend", (e) => {
  if (startY !== undefined && e.changedTouches[0].clientY - startY > 65)
    sheet.close();
  startY = undefined;
});
function details(link, group) {
  present(
    link.name,
    [
      [
        "Open service",
        "arrow",
        () => window.open(link.url, "_blank", "noopener,noreferrer"),
      ],
      [
        "Copy address",
        "copy",
        async () => {
          try {
            await navigator.clipboard.writeText(link.url);
            if ($("#error").textContent === "Could not copy address.")
              $("#error").textContent = "";
            notify("Address copied");
          } catch {
            clearNotice();
            $("#error").textContent = "Could not copy address.";
          }
        },
      ],
      ["Edit link", "pencil", () => editLink(group, link)],
    ],
    link,
    group,
  );
}
function actionsMenu() {
  const themePreference = storedTheme();
  present("Dashboard", [
    ["Build with AI", "spark", agent],
    ["Import", "folder", importBoard],
    ["Export", "download", exportBoard],
    [
      compact ? "Grid view" : "List view",
      compact ? "grid" : "lines",
      () => {
        compact = !compact;
        localStorage.nucleusLayout = compact ? "list" : "grid";
        renderGroups();
      },
    ],
    [
      "Light appearance",
      "sun",
      () => applyTheme("light"),
      themePreference === "light",
    ],
    [
      "Dark appearance",
      "moon",
      () => applyTheme("dark"),
      themePreference === "dark",
    ],
    [
      "System appearance",
      "monitor",
      () => applyTheme(null),
      themePreference === null,
    ],
    ...(window.nucleusSignOut
      ? [["Sign out", "arrow", window.nucleusSignOut]]
      : []),
  ]);
}
function setView(live) {
  activity = live;
  search.value = "";
  finder.hidden = true;
  window.scrollTo(0, 0);
  render();
}
function tab(text, key, active, fn) {
  const b = button(text, fn);
  b.prepend(icon(key));
  b.setAttribute("aria-pressed", active);
  return b;
}
function renderDock() {
  const { editing } = state;
  dock.hidden = editing;
  if (editing) return;
  const tabs = el("div", null, "tabs");
  tabs.append(
    tab("Services", "grid", !activity, () => setView(false)),
    tab("Activity", "pulse", activity, () => setView(true)),
  );
  if (uptime) {
    uptime.replaceChildren(icon("server"), "Uptime");
    tabs.append(uptime);
  }
  dock.replaceChildren(tabs, tool("Search", "search", openSearch));
}

let readings = {};
function summary(link) {
  const reading = readings[link.url];
  if (!reading) return "";
  if (reading.status !== "ok")
    return reading.status === "loading" ? "Checking…" : "Data unavailable";
  return reading.summary
    .replace(
      /^Nodes online (.+?) · Guests running (.+)$/,
      "$1 nodes · $2 guests",
    )
    .replace(/^(\d+\/\d+) monitors? up/, "$1 up")
    .replace("containers running", "running");
}
function updateReadings(data) {
  readings = data;
  if (!state.board || state.editing) return;
  if (activity) {
    const focused = document.activeElement
      .closest(".row")
      ?.querySelector("a")
      ?.getAttribute("href");
    const isTool = document.activeElement.matches("button");
    renderGroups();
    if (focused) {
      const item = [...document.querySelectorAll(".row a")].find(
        (a) => a.getAttribute("href") === focused,
      );
      (isTool ? item?.nextElementSibling : item)?.focus({
        preventScroll: true,
      });
    }
    return;
  }
  for (const node of document.querySelectorAll(".item[href]")) {
    const label = node.querySelector("span:not(.badge)");
    if (!label) continue;
    const text = summary({ url: node.getAttribute("href") });
    let sub = label.querySelector("em");
    if (!text) {
      sub?.remove();
      continue;
    }
    if (!sub) label.append((sub = el("em")));
    if (sub.textContent !== text) sub.textContent = text;
  }
}
function filterGroups() {
  const q = search.value.trim().toLowerCase();
  const root = $("#groups");
  let visible = false;
  for (const section of root.querySelectorAll("section")) {
    let matches = 0;
    for (const row of section.querySelectorAll(".row")) {
      const hide = !row.dataset.search.includes(q);
      if (row.hidden !== hide) row.hidden = hide;
      if (!hide) matches++;
    }
    const count = section.querySelector(".count");
    if (count.textContent !== String(matches)) count.textContent = matches;
    const hide = !!q && !matches;
    if (section.hidden !== hide) section.hidden = hide;
    if (!hide) visible = true;
  }
  const empty = root.querySelector(".empty");
  if (visible) empty?.remove();
  else {
    const message =
      activity && !q
        ? "No live readings yet. Configure a service integration to see its activity."
        : "No matching services.";
    if (!empty) root.append(el("p", message, "empty"));
    else if (empty.textContent !== message) empty.textContent = message;
  }
}
function renderGroups() {
  const { editing, board } = state;
  editor?.cancelDrag();
  const root = $("#groups");
  root.replaceChildren();
  root.classList.add("launcher");
  root.classList.toggle("editing", editing);
  root.classList.toggle("compact", compact && !activity);
  root.classList.toggle("activity", activity && !editing);
  board.groups.forEach((group, i) => {
    const section = el("section");
    const title = el("h2");
    section.append(title);
    if (editing) {
      const edit = () => editor.editGroup(group);
      const name = button(group.name, edit, "edit-name");
      name.setAttribute("aria-label", "Edit group " + group.name);
      title.append(
        editor.dragHandle(board.groups, i),
        name,
        editor.controls(board.groups, i, edit),
        tool("Add link to " + group.name, "plus", () => editLink(group)),
      );
    } else title.append(icon(group.icon), el("span", group.name));
    const list = el("div", null, "list");
    group.links.forEach((link, j) => {
      if (activity && !editing && !readings[link.url]) return;
      const row = el("div", null, "row");
      if (!editing)
        row.dataset.search = [link.name, link.url, group.name]
          .join(" ")
          .toLowerCase();
      const item = editing
        ? button("", () => editLink(group, link), "item")
        : el("a", null, "item");
      if (!editing) {
        item.setAttribute("href", link.url);
        item.rel = "noreferrer";
      }
      const label = el("span", link.name);
      const sub = editing ? "" : summary(link);
      if (sub) label.append(el("em", sub));
      item.append(badge(link, group, row), label);
      if (editing) item.setAttribute("aria-label", "Edit link " + link.name);
      else if (activity) item.append(live.metrics(readings[link.url]));
      row.append(item);
      if (!editing)
        row.append(
          tool("Details for " + link.name, "more", () => details(link, group)),
        );
      if (editing) {
        row.prepend(editor.dragHandle(group.links, j));
        row.append(
          editor.controls(group.links, j, () => editLink(group, link)),
        );
      }
      list.append(row);
    });
    if (list.childElementCount) section.append(list);
    else if (activity) return;
    if (!editing) title.append(el("span", list.childElementCount, "count"));
    if (!list.childElementCount)
      section.append(button("+ Add link", () => editLink(group)));
    root.append(section);
  });
  if (search.value || !root.childElementCount) filterGroups();
}
function exportBoard() {
  const a = el("a");
  a.href = URL.createObjectURL(
    new Blob([JSON.stringify(state.board, null, 2)], {
      type: "application/json",
    }),
  );
  a.download = "nucleus.json";
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}
function render() {
  $("#error").textContent = "";
  const { board, base, editing } = state;
  const heading = $("h1");
  heading.textContent = activity && !editing ? "Activity" : board.title;
  renderDock();
  if (!editing) $("#mode").textContent = base ? "" : "Example · Sample links";
  if (editing) {
    finder.hidden = true;
    search.value = "";
    activity = false;
  }
  const nav = $("nav");
  nav.replaceChildren(
    tool("Dashboard options", "more", actionsMenu),
    tool("Build with AI", "spark", agent),
    tool(
      "Switch appearance",
      document.documentElement.dataset.theme === "dark" ? "sun" : "moon",
      () => {
        applyTheme(
          document.documentElement.dataset.theme === "dark" ? "light" : "dark",
        );
      },
    ),
  );
  const tools = $("#tools");
  tools.replaceChildren();
  if (editing) editor.renderTools(heading, tools);
  else {
    $("#review").replaceChildren();
    const start = button(
      "Edit dashboard",
      () => edit((editor) => editor.start()),
      "primary",
    );
    start.prepend(icon("pencil"));
    tools.append(start);
  }
  renderGroups();
}
try {
  state.base = await api("/board");
  if (!state.base) state.example = await api("/example.json");
  state.board = structuredClone(state.base ?? state.example);
  render();
  if ($("header[data-live]")) {
    import("./live.js")
      .then((module) => {
        live = module;
        live.watchReadings(updateReadings);
      })
      .catch(() => {
        $("#error").textContent = "Could not load live readings.";
      });
  }
  if (location.hash === "#review") await review();
} catch (e) {
  $("#groups").replaceChildren();
  $("#error").textContent = e.message;
  $("#error").append(button("Retry", () => location.reload()));
} finally {
  $("#groups").removeAttribute("aria-busy");
}

window.addEventListener("hashchange", () => {
  if (location.hash === "#review") review();
});
