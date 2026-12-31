let readings = {};
let timer;
let pending = false;
let enabled = true;

let update;

export function watchReadings(callback) {
  update = callback;
  document.addEventListener("visibilitychange", refresh);
  refresh();
}

// /live exposes display strings only. Preserve unfamiliar summaries verbatim.
export function metrics({ status, summary }) {
  const body = document.createElement("div");
  body.className = "metrics";
  if (status !== "ok") {
    body.textContent =
      status === "loading" ? "Waiting for data…" : "Data unavailable";
    return body;
  }
  function value(label, count, total) {
    const cell = document.createElement("div");
    const number = document.createElement("b");
    number.textContent = count;
    if (total) {
      const denominator = document.createElement("span");
      denominator.textContent = "/" + total;
      number.append(denominator);
    }
    cell.append(number, label);
    if (Number(total) > 0) {
      const bar = document.createElement("progress");
      bar.max = Number(total);
      bar.value = Number(count);
      bar.setAttribute("aria-hidden", "true");
      cell.append(bar);
    }
    body.append(cell);
  }
  const cluster = summary.match(
    /^Nodes online (\d+)\/(\d+) · Guests running (\d+)\/(\d+)$/,
  );
  const library = summary.match(/^(\d+) movies · (\d+) series$/);
  const ratio = summary.match(
    /^(\d+)\/(\d+) (containers running|monitors? up)(?: · (.+))?$/,
  );
  if (cluster) {
    value("Nodes online", cluster[1], cluster[2]);
    value("Guests running", cluster[3], cluster[4]);
  } else if (library) {
    value("Movies", library[1]);
    value("Series", library[2]);
  } else if (ratio) {
    value(ratio[3][0].toUpperCase() + ratio[3].slice(1), ratio[1], ratio[2]);
    if (ratio[4]) {
      const detail = document.createElement("span");
      detail.textContent = ratio[4];
      body.append(detail);
    }
  } else body.textContent = summary;
  return body;
}

async function refresh() {
  clearTimeout(timer);
  if (pending || document.hidden || !enabled) return;
  pending = true;
  try {
    const response = await fetch("/live", {
      signal: AbortSignal.timeout(10000),
    });
    if (!response.ok) throw Error();
    readings = await response.json();
    enabled = Object.keys(readings).length > 0;
  } catch {
    for (const key of Object.keys(readings))
      readings[key] = { status: "error" };
  } finally {
    pending = false;
  }
  update(readings);
  if (enabled && !document.hidden) {
    const loading = Object.values(readings).some((r) => r.status === "loading");
    timer = setTimeout(refresh, loading ? 3000 : 60000);
  }
}
