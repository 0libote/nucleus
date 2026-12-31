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
  detailValidator,
  detailLoad,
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
function summarize(history) {
  const items = (history || []).slice(-60);
  if (!items.length) return "No checks recorded yet";
  const counts = {};
  for (const item of items) {
    const status = typeof item === "string" ? item : item?.status;
    if (states[status]) counts[status] = (counts[status] || 0) + 1;
  }
  const parts = Object.entries(states)
    .filter(([status]) => counts[status])
    .map(([status, label]) => counts[status] + " " + label.toLowerCase());
  const missing = 60 - items.length;
  return (
    items.length +
    (items.length === 1 ? " check" : " checks") +
    ", newest on the right" +
    (parts.length ? ": " + parts.join(", ") : "") +
    (missing
      ? ". " +
        missing +
        " earlier " +
        (missing === 1 ? "slot has" : "slots have") +
        " no recorded check" +
        (missing === 1 ? "" : "s")
      : "")
  );
}
function strip(history, size) {
  const items = (history || []).slice(-60);
  const summary = summarize(items);
  const bars = el("div", "bars " + size + (items.length ? "" : " empty"));
  bars.setAttribute("role", "img");
  bars.setAttribute(
    "aria-label",
    (size === "large" ? "Check history. " : "") + summary,
  );
  if (!items.length) {
    bars.append(el("span", "bar-empty", "No checks recorded yet"));
    return bars;
  }
  for (const sample of items) {
    const status = typeof sample === "string" ? sample : sample?.status;
    const bar = el("i", states[status] ? status : "missing");
    if (sample && typeof sample === "object" && size === "large")
      bar.title = [
        date(sample.time),
        states[status] || status,
        latency(sample),
        sample.message,
      ]
        .filter(Boolean)
        .join(" · ");
    bars.append(bar);
  }
  return bars;
}
function legend() {
  const items = [...Object.entries(states), ["missing", "No check"]].map(
    ([status, label]) =>
      el("span", "legend-item", el("i", "swatch " + status), label),
  );
  return el(
    "div",
    "legend",
    ...items,
    el(
      "small",
      "legend-note",
      "Newest on the right. Fewer than 60 bars means earlier checks were not recorded.",
    ),
  );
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
    (m) =>
      (!status || status === m.status) &&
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
  const keys = entries.map((m) =>
    JSON.stringify([m.id, m.name, m.status, pct(m.uptime24), m.statuses]),
  );
  if (!entries.length || entries.length !== directoryKeys.length)
    list.replaceChildren();
  entries.forEach((m, index) => {
    const previous = list.children[index];
    if (previous && keys[index] === directoryKeys[index]) {
      previous.classList.toggle("active", id === m.id);
      return;
    }
    const link = monitorLink(
      m,
      row(
        el("b", "", m.name),
        badge(m.status),
        el("small", "rate " + m.status, pct(m.uptime24)),
      ),
      strip(m.statuses, "mini"),
    );
    link.title = m.name + " · " + states[m.status];
    link.setAttribute(
      "aria-label",
      link.title +
        " · " +
        pct(m.uptime24) +
        " uptime over 24 hours · " +
        summarize(m.statuses),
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
function incidents(entry) {
  return panel(
    el("h2", "", "Incidents"),
    table(
      ["Started", "Resolved", "Message"],
      entry.incidents
        .slice()
        .sort(
          (a, b) =>
            Number(a.end != null) - Number(b.end != null) || b.start - a.start,
        )
        .map((i) => [
          date(i.start),
          i.end ? date(i.end) : el("span", "badge down", "Ongoing"),
          i.message,
        ]),
      "No incidents recorded.",
    ),
  );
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
    legend(),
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
    incidents(entry),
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
function focusKey(node) {
  if (node.tagName === "BUTTON")
    return { tag: "BUTTON", attr: null, value: node.textContent };
  for (const attr of ["aria-label", "id", "name", "href", "placeholder"]) {
    const value = node.getAttribute(attr);
    if (value != null) return { tag: node.tagName, attr, value };
  }
  return null;
}
function renderDetail(entry) {
  const view = $("#view");
  view.removeAttribute("aria-busy");
  const offsets = new Map(
    Array.from(view.querySelectorAll(".scroll"), (node) => [
      node.previousElementSibling.textContent,
      [node.scrollLeft, node.scrollTop],
    ]),
  );
  const active = view.contains(document.activeElement)
    ? document.activeElement
    : null;
  const focus = active ? focusKey(active) : null;
  view.replaceChildren(...detail(entry));
  if (view.dataset.id === selected())
    view
      .querySelectorAll(".scroll")
      .forEach((node) =>
        node.scrollTo(
          ...(offsets.get(node.previousElementSibling.textContent) || [0, 0]),
        ),
      );
  view.dataset.id = selected();
  if (focus) {
    const target =
      focus.attr === null
        ? Array.from(view.querySelectorAll("button")).find(
            (b) => b.textContent === focus.value,
          )
        : Array.from(view.querySelectorAll(focus.tag)).find(
            (node) => node.getAttribute(focus.attr) === focus.value,
          );
    target?.focus({ preventScroll: true });
  }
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
async function refreshDetail() {
  const id = selected();
  if (!id || id === "overview" || busy) return;
  const load = (detailLoad = Symbol());
  try {
    const response = await fetch(
      api + "/" + id,
      detailValidator ? { headers: { "If-None-Match": detailValidator } } : {},
    );
    if (load !== detailLoad || id !== selected()) return;
    if (response.status === 404) {
      history.replaceState(null, "", "#overview");
      navigate();
      return;
    }
    if (response.status === 304) {
      $("#detailError").textContent = "";
      return;
    }
    await checkResponse(response);
    const entry = await response.json();
    if (load !== detailLoad || id !== selected()) return;
    $("#detailError").textContent = "";
    renderDetail(entry);
    detailValidator = response.headers.get("ETag");
  } catch (error) {
    if (load !== detailLoad || id !== selected()) return;
    $("#detailError").textContent =
      "Could not update monitor. " + error.message;
    if (!detailValidator) {
      $("#view").removeAttribute("aria-busy");
      $("#view").replaceChildren(button("Retry", refreshDetail));
    }
  } finally {
    if (load === detailLoad) detailLoad = undefined;
  }
}
async function refresh() {
  if (busy) return;
  const load = (loading = Symbol());
  try {
    const response = await fetch(
      api + "/summary",
      validator ? { headers: { "If-None-Match": validator } } : {},
    );
    if (load !== loading) return;
    if (response.status === 304 && data) {
      $("#error").textContent = "";
      return true;
    }
    await checkResponse(response);
    const next = await response.json();
    if (load !== loading) return;
    $("#error").textContent = "";
    validator = response.headers.get("ETag");
    const initial = !data;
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
      new Set(data.monitors.flatMap((m) => m.tags)),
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
    directory();
    if (initial) revealSelection();
    return true;
  } catch (error) {
    if (load === loading) {
      $("#error").textContent = "Could not update monitors. " + error.message;
      if (!data) {
        $("#list").removeAttribute("aria-busy");
        $("#list").replaceChildren(button("Retry", refresh));
      }
    }
  } finally {
    if (load === loading) loading = false;
  }
}
const dialog = $("dialog");
function swipeToDismiss(sheet, form, canDismiss) {
  const media = matchMedia("(max-width: 760px)");
  let touch;
  function inHandle(target, y) {
    if (y - sheet.getBoundingClientRect().top > 90) return false;
    return (
      target === sheet ||
      target === form ||
      (target instanceof Element && !!target.closest("h2"))
    );
  }
  sheet.addEventListener(
    "touchstart",
    (event) => {
      if (touch) {
        if (event.touches.length > 1) touch = undefined;
        return;
      }
      if (
        !media.matches ||
        !sheet.open ||
        !canDismiss() ||
        event.touches.length !== 1 ||
        sheet.scrollTop > 0
      )
        return;
      const start = event.touches[0];
      if (!inHandle(event.target, start.clientY)) return;
      touch = { id: start.identifier, x: start.clientX, y: start.clientY };
    },
    { passive: true },
  );
  sheet.addEventListener(
    "touchmove",
    (event) => {
      if (!touch) return;
      if (event.touches.length !== 1) {
        touch = undefined;
        return;
      }
      const point = event.touches[0];
      const dy = point.clientY - touch.y;
      if (
        event.cancelable &&
        canDismiss() &&
        dy > 4 &&
        dy > Math.abs(point.clientX - touch.x)
      )
        event.preventDefault();
    },
    { passive: false },
  );
  sheet.addEventListener("touchend", (event) => {
    if (!touch) return;
    const point = Array.from(event.changedTouches).find(
      (candidate) => candidate.identifier === touch.id,
    );
    if (!point) return;
    const dy = point.clientY - touch.y;
    const dx = point.clientX - touch.x;
    const dismiss = dy > 65 && dy > Math.abs(dx);
    touch = undefined;
    if (dismiss && canDismiss() && sheet.open) sheet.close();
  });
  sheet.addEventListener("touchcancel", () => {
    touch = undefined;
  });
}
swipeToDismiss(dialog, dialog.querySelector("form"), () => !busy);
async function mutate(url, body, method = "POST") {
  if (busy) return;
  busy = true;
  loading = false;
  detailLoad = validator = detailValidator = undefined;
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
  if (ok) {
    if ($("#view").dataset.id === selected()) refreshDetail();
    await refresh();
  }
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
  const choices = [...new Set([...(data?.channels ?? []), ...notify])].map(
    (channel) => {
      const option = toggle(channel, notify.includes(channel));
      alerts.append(option);
      return { channel, control: option.firstChild };
    },
  );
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
function navigate() {
  if (
    selected() &&
    !/^[a-f0-9]+$/i.test(selected()) &&
    selected() !== "overview"
  )
    history.replaceState(null, "", "#overview");
  const overview = !selected() || selected() === "overview";
  $("main").classList.toggle("overview", overview);
  browse(false);
  detailValidator = detailLoad = undefined;
  $("#detailError").textContent = "";
  const view = $("#view");
  view.dataset.id = selected();
  view.replaceChildren();
  if (!overview) {
    view.setAttribute("aria-busy", "true");
    view.append(el("p", "muted", "Loading monitor…"));
    refreshDetail();
  }
  directory();
  revealSelection();
  scrollTo(0, 0);
}
window.onhashchange = navigate;
const pollInterval = 10000;
let timer = setTimeout(poll, pollInterval);
function poll() {
  timer = setTimeout(poll, pollInterval);
  if (document.hidden || dialog.open) return;
  if (!loading) refresh();
  if (!detailLoad) refreshDetail();
}
document.onvisibilitychange = async () => {
  if (document.hidden) return;
  const due = performance.now() + pollInterval;
  refreshDetail();
  if (await refresh()) {
    clearTimeout(timer);
    timer = setTimeout(poll, due - performance.now());
  }
};
refresh();
navigate();
