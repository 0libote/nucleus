const $ = (selector) => document.querySelector(selector);
function el(tag, cls, ...children) {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  node.append(...children);
  return node;
}
function button(label, action, cls) {
  const b = el("button", cls, label);
  b.type = "button";
  b.onclick = action;
  return b;
}
const states = {
  up: "Up",
  down: "Down",
  pending: "Pending",
  maintenance: "Maintenance",
  paused: "Paused",
  unknown: "Unknown",
};
const kinds = {
  http: "HTTP(S)",
  keyword: "HTTP keyword",
  json: "HTTP JSON",
  tcp: "TCP port",
  dns: "DNS",
  ping: "Ping",
  websocket: "WebSocket",
  push: "Push",
  docker: "Docker",
  steam: "Steam",
};
const api = "/api/uptime";
let data,
  validator,
  busy = false,
  loading = false;
const formatter = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false,
});
const date = (time) => (time ? formatter.format(time * 1000) : "—");
const pct = (value) => (value == null ? "—" : Number(value.toFixed(2)) + "%");
const selected = () => location.hash.slice(1);
const badge = (status) => el("span", "badge " + status, states[status]);
const latency = (s) => (s.status === "up" ? s.latency + " ms" : "—");
const row = (...items) => el("div", "row", ...items);
const panel = (...items) => el("section", "panel", ...items);
const metric = (title, value, cls) =>
  el("div", "metric", el("span", "muted", title), el("strong", cls, value));
function strip(history, size) {
  const bars = el("div", "bars " + size);
  bars.setAttribute("aria-label", history.length + " recent checks");
  for (let i = history.length - 60; i < history.length; i++) {
    const sample = history[i];
    const bar = el("i", sample?.status);
    if (sample && size === "large")
      bar.title = [
        date(sample.time),
        states[sample.status],
        latency(sample),
        sample.message,
      ].join(" · ");
    bars.append(bar);
  }
  return bars;
}
function monitorLink(m, ...children) {
  const link = el("a", "", ...children);
  link.href = "#" + m.id;
  return link;
}
function readSession() {
  try {
    return JSON.parse(sessionStorage.getItem("nucleus.uptime")) || {};
  } catch {
    return {};
  }
}
function remember() {
  try {
    sessionStorage.setItem(
      "nucleus.uptime",
      JSON.stringify({
        id: selected(),
        query: $("#query").value,
        status: $("#status").value,
        tag: $("#tag").value,
      }),
    );
  } catch {}
}
let directoryKeys = [];
function directory() {
  if (!data) return;
  const term = $("#query").value.trim().toLowerCase(),
    status = $("#status").value,
    tag = $("#tag").value;
  const entries = data.monitors.filter(
    ({ monitor: m, current }) =>
      (!status || status === current.status) &&
      (!tag || m.tags.includes(tag)) &&
      [m.name, m.target, kinds[m.kind], ...m.tags].some((value) =>
        value.toLowerCase().includes(term),
      ),
  );
  $("#count").textContent =
    entries.length + " monitor" + (entries.length === 1 ? "" : "s");
  const list = $("#list");
  const focused = list.contains(document.activeElement)
    ? document.activeElement.hash
    : null;
  const top = list.scrollTop;
  const id = selected();
  const keys = entries.map(({ monitor: m, current, history, uptime24 }) =>
    JSON.stringify([
      m.id,
      m.name,
      current.status,
      pct(uptime24),
      history.length,
      history.slice(-60).map((sample) => sample.status),
    ]),
  );
  if (!entries.length || entries.length !== directoryKeys.length)
    list.replaceChildren();
  entries.forEach(({ monitor: m, current, history, uptime24 }, index) => {
    const previous = list.children[index];
    if (previous && keys[index] === directoryKeys[index]) {
      previous.classList.toggle("active", id === m.id);
      return;
    }
    const link = monitorLink(
      m,
      row(
        el("b", "", m.name),
        el("small", "rate " + current.status, pct(uptime24)),
      ),
      strip(history, "mini"),
    );
    link.title = m.name + " · " + states[current.status];
    link.setAttribute(
      "aria-label",
      link.title + " · " + pct(uptime24) + " uptime",
    );
    link.classList.toggle("active", id === m.id);
    if (previous) previous.replaceWith(link);
    else list.append(link);
  });
  directoryKeys = keys;
  list.scrollTop = top;
  if (focused)
    Array.from(list.children)
      .find((link) => link.hash === focused)
      ?.focus({ preventScroll: true });
  if (!entries.length)
    list.append(
      el(
        "p",
        "muted",
        data.monitors.length ? "No matching monitors." : "No monitors yet.",
      ),
    );
}
function table(headers, rows, empty) {
  if (!rows.length) return el("p", "empty", empty);
  const grid = el(
    "table",
    "",
    el("thead", "", el("tr", "", ...headers.map((h) => el("th", "", h)))),
    el(
      "tbody",
      "",
      ...rows.map((cells) =>
        el(
          "tr",
          "",
          ...cells.map((cell, index) =>
            el("td", headers[index].toLowerCase(), cell),
          ),
        ),
      ),
    ),
  );
  return el("div", "scroll", grid);
}
function incidents(entries, all) {
  const records = entries
    .flatMap(({ monitor, incidents }) =>
      incidents.map((i) => ({ ...i, monitor })),
    )
    .sort(
      (a, b) =>
        Number(a.end != null) - Number(b.end != null) || b.start - a.start,
    );
  return panel(
    el("h2", "", "Incidents"),
    table(
      [...(all ? ["Monitor"] : []), "Started", "Resolved", "Message"],
      records.map((i) => [
        ...(all ? [monitorLink(i.monitor, i.monitor.name)] : []),
        date(i.start),
        i.end ? date(i.end) : el("span", "badge down", "Ongoing"),
        i.message,
      ]),
      "No incidents recorded.",
    ),
  );
}
function overview() {
  const entries = data.monitors;
  const counts = el("section", "panel metrics totals");
  for (const [status, label] of Object.entries(states)) {
    const total = entries.filter((e) => e.current.status === status).length;
    if (!total && status === "unknown") continue;
    counts.append(metric(label, total, status));
  }
  const events = entries
    .flatMap(({ monitor, history }) => history.map((s) => ({ ...s, monitor })))
    .sort((a, b) => b.time - a.time);
  return [
    el("h1", "", "Overview"),
    counts,
    incidents(entries, true),
    panel(
      el("h2", "", "Latest checks"),
      table(
        ["Monitor", "Status", "Time", "Latency", "Message"],
        events
          .slice(0, 30)
          .map((s) => [
            monitorLink(s.monitor, s.monitor.name),
            badge(s.status),
            date(s.time),
            latency(s),
            s.message,
          ]),
        entries.length
          ? "Waiting for checks."
          : "Add a monitor to start checking your services.",
      ),
    ),
  ];
}
function chart(history) {
  const samples = history.filter((s) => s.status === "up");
  if (!samples.length) return el("p", "empty", "No successful checks yet.");
  const max = Math.max(1, ...samples.map((s) => s.latency));
  const ceiling = Math.ceil(max / 4) * 4;
  const graph = el("div", "graph");
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 600 140");
  svg.setAttribute("preserveAspectRatio", "none");
  const labels = el("div", "axis");
  for (let i = 4; i >= 0; i--) labels.append(el("span", "", (ceiling * i) / 4));
  let points = [];
  const line = () => {
    if (!points.length) return;
    const path = document.createElementNS(svg.namespaceURI, "polyline");
    path.setAttribute("points", points.join(" "));
    svg.append(path);
    points = [];
  };
  const start = history[0].time,
    end = history.at(-1).time;
  for (const s of history) {
    if (s.status !== "up") {
      line();
      continue;
    }
    const x = end === start ? 300 : (600 * (s.time - start)) / (end - start),
      y = 140 * (1 - s.latency / ceiling);
    points.push(x + "," + y);
    const dot = document.createElementNS(svg.namespaceURI, "circle");
    dot.setAttribute("cx", x);
    dot.setAttribute("cy", y);
    dot.setAttribute("r", 2.6);
    const title = document.createElementNS(svg.namespaceURI, "title");
    title.textContent = date(s.time) + " · " + latency(s);
    dot.append(title);
    svg.append(dot);
  }
  line();
  graph.append(labels, svg);
  return el(
    "div",
    "",
    graph,
    row(el("small", "muted", date(start)), el("small", "muted", date(end))),
  );
}
function detail(entry) {
  const { monitor: m, current, history, uptime24, uptime30 } = entry;
  const actions = el(
    "div",
    "actions",
    button(m.paused ? "Resume" : "Pause", () =>
      mutate(api, { ...m, paused: !m.paused }),
    ),
    button("Edit", () => editor(m)),
    button("Clone", () => editor(m, true)),
    button(
      "Delete",
      () => {
        if (confirm("Delete “" + m.name + "” and its history?"))
          mutate(api + "/" + m.id, undefined, "DELETE");
      },
      "danger",
    ),
  );
  if (!m.paused && m.kind !== "push")
    actions.prepend(
      button("Check now", () => mutate(api + "/" + m.id + "/check"), "primary"),
    );
  const title = el("div", "title", el("h1", "", m.name), badge(current.status));
  const info = el(
    "div",
    "info",
    el(
      "span",
      "muted",
      kinds[m.kind] + " · " + (m.target || "Incoming heartbeat"),
    ),
    ...m.tags.map((t) => el("span", "tag", t)),
  );
  const beats = panel(
    row(
      el("h2", "", "Heartbeats"),
      el("small", "muted", "Interval " + m.interval + "s"),
    ),
    strip(history, "large"),
    row(
      el("small", "muted", history.length + " recent checks"),
      el("small", "muted", date(current.time)),
    ),
    el("p", "message", current.message),
  );
  if (m.kind === "push" && m.options.token) {
    const input = el("input");
    input.readOnly = true;
    input.setAttribute("aria-label", "Push URL");
    input.value =
      location.origin + "/push/" + encodeURIComponent(m.options.token);
    input.onclick = () => input.select();
    beats.append(el("label", "", "Push URL · GET or POST", input));
  }
  return [
    title,
    info,
    actions,
    beats,
    el(
      "section",
      "panel metrics",
      metric("Latency", latency(current)),
      metric("Uptime · 24h", pct(uptime24)),
      metric("Uptime · 30d", pct(uptime30)),
    ),
    panel(el("h2", "", "Response time (ms)"), chart(history)),
    incidents([entry], false),
    panel(
      el("h2", "", "Check history"),
      table(
        ["Status", "Time", "Latency", "Message"],
        history
          .slice()
          .reverse()
          .map((s) => [badge(s.status), date(s.time), latency(s), s.message]),
        "Waiting for checks.",
      ),
    ),
  ];
}
let lastDetail;
function render(source = "navigation") {
  if (!data) return;
  const entry = data.monitors.find((e) => e.monitor.id === selected());
  if (!entry && selected() && selected() !== "overview") {
    if (loading && source === "navigation") return;
    history.replaceState(null, "", "#overview");
  }
  remember();
  $("#overviewLink").classList.toggle("active", !entry);
  if (source === "snapshot") directory();
  else {
    const list = $("#list");
    list.querySelector(".active")?.classList.remove("active");
    if (entry)
      Array.from(list.children)
        .find((link) => link.hash === location.hash)
        ?.classList.add("active");
  }
  const detailKey = entry && JSON.stringify(entry);
  if (entry && detailKey === lastDetail) return;
  lastDetail = detailKey;
  const view = $("#view");
  const offsets = new Map(
    Array.from(view.querySelectorAll(".scroll"), (node) => [
      node.previousElementSibling.textContent,
      [node.scrollLeft, node.scrollTop],
    ]),
  );
  const focus = view.contains(document.activeElement)
    ? document.activeElement.textContent
    : null;
  view.replaceChildren(...(entry ? detail(entry) : overview()));
  if (view.dataset.id === selected())
    view
      .querySelectorAll(".scroll")
      .forEach((node) =>
        node.scrollTo(
          ...(offsets.get(node.previousElementSibling.textContent) || [0, 0]),
        ),
      );
  view.dataset.id = selected();
  if (focus)
    Array.from(view.querySelectorAll("button"))
      .find((b) => b.textContent === focus)
      ?.focus({ preventScroll: true });
}
async function request(url, method = "GET", body) {
  const response = await fetch(url, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  await checkResponse(response);
  if (response.status !== 204) return response.json();
}
async function checkResponse(response) {
  if (response.ok) return;
  if (response.status === 401 || response.status === 403) {
    validator = data = undefined;
    document.body.hidden = true;
    location.reload();
  }
  throw Error((await response.text()) || response.statusText);
}
async function refresh() {
  if (busy) return;
  const load = (loading = Symbol());
  try {
    const response = await fetch(
      api,
      validator ? { headers: { "If-None-Match": validator } } : {},
    );
    if (load !== loading) return;
    if (response.status === 304 && data) {
      $("#error").textContent = "";
      if ($("#view").dataset.id !== selected()) render("unchanged");
      return true;
    }
    await checkResponse(response);
    const next = await response.json();
    if (load !== loading) return;
    $("#error").textContent = "";
    validator = response.headers.get("ETag");
    const initial = !data;
    $("#view").removeAttribute("aria-busy");
    $("#list").removeAttribute("aria-busy");
    data = next;
    $("#add").disabled = false;
    const link = $("#kuma");
    link.hidden = true;
    if (/^https?:\/\//i.test(data.kuma_url)) {
      link.href = data.kuma_url;
      link.hidden = false;
    }
    const tags = $("#tag"),
      last = initial ? saved.tag : tags.value;
    const names = Array.from(
      new Set(data.monitors.flatMap((e) => e.monitor.tags)),
    ).sort();
    if (
      names.length !== tags.options.length - 1 ||
      names.some((name, i) => tags.options[i + 1].value !== name)
    ) {
      tags.replaceChildren(
        new Option("All tags", ""),
        ...names.map((t) => new Option(t, t)),
      );
    }
    tags.value = last || "";
    if (tags.selectedIndex < 0) tags.selectedIndex = 0;
    render("snapshot");
    if (initial) revealSelection();
    return true;
  } catch (error) {
    if (load === loading) {
      $("#error").textContent = "Could not update monitors. " + error.message;
      if (!data) {
        $("#view").removeAttribute("aria-busy");
        $("#list").removeAttribute("aria-busy");
        $("#view").replaceChildren(button("Retry", refresh));
      }
    }
  } finally {
    if (load === loading) loading = false;
  }
}
const dialog = $("dialog");
async function mutate(url, body, method = "POST") {
  if (busy) return;
  busy = true;
  loading = false;
  validator = undefined;
  $("#problem").textContent = "";
  const controls = document.querySelectorAll(
    "article button, form button, #add",
  );
  controls.forEach((b) => (b.disabled = true));
  let ok = false;
  try {
    const result = await request(url, method, body);
    if (dialog.open) dialog.close();
    if (result?.id) location.hash = result.id;
    if (method === "DELETE") location.hash = "overview";
    ok = true;
  } catch (error) {
    const message = $(dialog.open ? "#problem" : "#error");
    message.textContent = error.message;
    message.scrollIntoView({ block: "center" });
  } finally {
    busy = false;
    controls.forEach((b) => (b.disabled = false));
  }
  if (ok) await refresh();
}
function input(value = "", type = "text", required = true) {
  const control = el("input");
  control.type = type;
  control.value = value;
  control.required = required;
  return control;
}
function number(value, min, max) {
  const control = input(value, "number");
  control.min = min;
  control.max = max;
  return control;
}
function select(values, value) {
  const control = el("select");
  for (const [key, label] of Object.entries(values))
    control.add(new Option(label, key));
  control.value = value;
  return control;
}
function field(label, control) {
  return el("label", "", label, control);
}
function toggle(label, checked) {
  const control = input("", "checkbox", false);
  control.checked = checked;
  return el("label", "toggle", control, label);
}
function localTime(time) {
  if (!time) return "";
  const d = new Date(time * 1000);
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000)
    .toISOString()
    .slice(0, 19);
}
function editor(m, clone = false) {
  const name = input((m?.name || "") + (clone ? " copy" : ""));
  const kind = select(kinds, m?.kind || "http");
  const target = input(m?.target);
  const specific = el("div", "stack");
  let readOptions;
  function configure() {
    const k = kind.value;
    const opts = k === m?.kind ? m.options : {};
    const hints = {
      http: "https://example.com",
      keyword: "https://example.com",
      json: "https://example.com/health",
      websocket: "wss://example.com",
      tcp: "host:443",
      steam: "host:27015",
      dns: "example.com",
      ping: "Host or IP",
      docker: "Restricted proxy container inspect URL",
    };
    target.placeholder = hints[k] || "";
    specific.replaceChildren(
      k === "push"
        ? el(
            "p",
            "muted",
            "Send GET or POST to the private URL shown after saving.",
          )
        : field("Target", target),
    );
    const fields = {};
    const add = (key, label, control) => {
      fields[key] = control;
      specific.append(field(label, control));
    };
    if (k === "http")
      add(
        "method",
        "Method",
        select({ GET: "GET", HEAD: "HEAD" }, opts.method || "GET"),
      );
    if (k === "keyword") add("keyword", "Keyword", input(opts.keyword));
    if (k === "json") {
      add(
        "pointer",
        "JSON pointer (blank for root)",
        input(opts.pointer, "text", false),
      );
      add("expected", "Expected value", input(opts.expected, "text", false));
    }
    if (k === "dns") {
      add("server", "DNS server (IP:port)", input(opts.server));
      add(
        "record",
        "Record type",
        select({ A: "A", AAAA: "AAAA" }, opts.record || "A"),
      );
      add(
        "expected",
        "Expected address (optional)",
        input(opts.expected, "text", false),
      );
    }
    if (["http", "keyword", "json"].includes(k)) {
      const invert = toggle(
        k === "http" ? "Accept non-2xx instead of 2xx" : "Invert match",
        opts.invert,
      );
      fields.invert = invert.firstChild;
      specific.append(invert);
    }
    readOptions = () => {
      const result = { ...opts };
      if (clone) delete result.token;
      for (const [key, control] of Object.entries(fields))
        result[key] =
          control.type === "checkbox" ? control.checked : control.value;
      if (k === "dns" && !result.expected) delete result.expected;
      return result;
    };
  }
  kind.onchange = configure;
  configure();
  const interval = number(m?.interval ?? 60, 20, 86400),
    timeout = number(m?.timeout ?? 10, 1, 60),
    retries = number(m?.retries ?? 0, 0, 20);
  const tags = input(m?.tags.join(", "), "text", false);
  const paused = toggle("Start paused", m?.paused || false);
  if (m && !clone) paused.lastChild.textContent = "Paused";
  const alerts = el("div", "actions");
  const notify = m?.options.notify || [];
  const choices = [...new Set([...data.channels, ...notify])].map((channel) => {
    const option = toggle(channel, notify.includes(channel));
    alerts.append(option);
    return { channel, control: option.firstChild };
  });
  if (!choices.length)
    alerts.append(el("small", "muted", "No notification channels configured."));
  const windows = el("div", "stack");
  function addWindow(w) {
    const start = input(localTime(w?.start), "datetime-local"),
      end = input(localTime(w?.end), "datetime-local");
    start.step = end.step = 1;
    const line = el(
      "div",
      "window",
      field("Start", start),
      field("End", end),
      button("Remove", () => line.remove(), "danger"),
    );
    windows.append(line);
  }
  m?.options.maintenance?.forEach(addWindow);
  $("#heading").textContent = clone
    ? "Clone monitor"
    : m
      ? "Edit monitor"
      : "Add monitor";
  $("#fields").replaceChildren(
    field("Name", name),
    field("Monitor type", kind),
    specific,
    el(
      "div",
      "timing",
      field("Interval (s)", interval),
      field("Timeout (s)", timeout),
      field("Retries", retries),
    ),
    field("Tags (comma separated)", tags),
    paused,
    el("h3", "", "Alerts"),
    alerts,
    row(
      el("h3", "", "Maintenance · local time"),
      button("Add window", () => addWindow()),
    ),
    windows,
  );
  $("#problem").textContent = "";
  $("form").onsubmit = (event) => {
    event.preventDefault();
    const options = readOptions();
    options.notify = choices
      .filter((c) => c.control.checked)
      .map((c) => c.channel);
    options.maintenance = Array.from(windows.children, (line) => {
      const [start, end] = Array.from(
        line.querySelectorAll("input"),
        (c) => Date.parse(c.value) / 1000,
      );
      return { start, end };
    });
    if (options.maintenance.some((w) => !(w.start < w.end))) {
      $("#problem").textContent =
        "Each maintenance window must end after it starts.";
      return;
    }
    mutate(api, {
      id: clone ? "" : m?.id || "",
      name: name.value.trim(),
      kind: kind.value,
      target: kind.value === "push" ? "" : target.value.trim(),
      interval: +interval.value,
      timeout: +timeout.value,
      retries: +retries.value,
      paused: paused.firstChild.checked,
      tags: [
        ...new Set(
          tags.value
            .split(",")
            .map((v) => v.trim())
            .filter(Boolean),
        ),
      ],
      options,
    });
  };
  dialog.showModal();
  dialog.scrollTop = 0;
  name.focus();
}
function theme(dark) {
  document.documentElement.dataset.theme = dark ? "dark" : "light";

  $("#theme").title = dark ? "Light mode" : "Dark mode";
}
const scheme = matchMedia("(prefers-color-scheme: dark)");
function syncTheme() {
  const preference = localStorage.nucleusTheme;
  theme(preference === "dark" || (preference !== "light" && scheme.matches));
}
syncTheme();
scheme.addEventListener("change", syncTheme);
window.addEventListener("storage", syncTheme);
$("#theme").onclick = () => {
  theme(document.documentElement.dataset.theme !== "dark");
  localStorage.nucleusTheme = document.documentElement.dataset.theme;
};
$("#add").onclick = () => editor();
$("#cancel").onclick = () => dialog.close();
dialog.oncancel = (e) => {
  if (busy) e.preventDefault();
};
for (const [value, label] of Object.entries(states))
  $("#status").add(new Option(label, value));
const saved = readSession();
if (!location.hash && /^[a-f0-9]+$/.test(saved.id))
  history.replaceState(null, "", "#" + saved.id);
$("#query").value = saved.query || "";
if (Object.hasOwn(states, saved.status)) $("#status").value = saved.status;
for (const id of ["#query", "#status", "#tag"])
  $(id).oninput = () => {
    directory();
    if (data) remember();
  };
function revealSelection() {
  const list = $("#list"),
    active = list.querySelector(".active");
  if (active && list.clientHeight) {
    const delta =
      active.getBoundingClientRect().top - list.getBoundingClientRect().top;
    if (delta < 0 || delta + active.offsetHeight > list.clientHeight)
      list.scrollTop += delta;
  }
}
function browse(open) {
  $("#directory").classList.toggle("open", open);
  $("#browse").setAttribute("aria-expanded", open);
  if (open) revealSelection();
}
$("#browse").onclick = () =>
  browse(!$("#directory").classList.contains("open"));
$("#directory").onclick = (e) => {
  if (e.target.closest("a")) browse(false);
};
window.onhashchange = () => {
  browse(false);
  render();
  revealSelection();
  scrollTo(0, 0);
};
const pollInterval = 10000;
let timer = setTimeout(poll, pollInterval);
function poll() {
  timer = setTimeout(poll, pollInterval);
  if (!document.hidden && !loading && !dialog.open) refresh();
}
document.onvisibilitychange = async () => {
  if (document.hidden) return;
  const due = performance.now() + pollInterval;
  if (await refresh()) {
    clearTimeout(timer);
    timer = setTimeout(poll, due - performance.now());
  }
};
refresh();
