const fields = document.querySelectorAll("select");
const status = document.querySelector('[role="status"]');

function sync() {
  try {
    readPreferences();
    status.textContent = "";
  } catch {
    status.textContent = "Allow browser storage to use settings.";
    for (const field of fields) field.disabled = true;
    document.querySelector("button").disabled = true;
  }
}

function readPreferences() {
  for (const field of fields) {
    field.value = localStorage.getItem(field.name);
    if (field.selectedIndex < 0) field.selectedIndex = 0;
  }
}

function save(change, message) {
  try {
    change();
    sync();
    window.applyAppearance();
    status.textContent = message;
  } catch {
    sync();
    status.textContent =
      "Could not save. Check your browser’s storage permissions.";
  }
}

for (const field of fields) {
  field.onchange = () =>
    save(() => {
      if (field.selectedIndex === 0) localStorage.removeItem(field.name);
      else localStorage.setItem(field.name, field.value);
    }, "Saved");
}
document.querySelector("button").onclick = () =>
  save(() => {
    for (const field of fields) localStorage.removeItem(field.name);
  }, "Defaults restored");

window.addEventListener("storage", sync);
window.addEventListener("pageshow", sync);

const updates = document.querySelector("#updates");
const build = updates.querySelector("strong");
const message = updates.querySelector("small");
const action = updates.querySelector("button");

async function checkUpdates() {
  action.hidden = true;
  action.disabled = false;
  message.textContent = "Checking for updates…";
  try {
    const response = await fetch("/updates");
    if (!response.ok) throw new Error();
    const update = await response.json();
    build.textContent = `${update.channel} · ${update.current}`;
    if (update.pending) {
      message.textContent = "Update requested. Reload after Nucleus restarts.";
      return;
    }
    if (!update.latest) throw new Error();
    if (!update.available) {
      message.textContent = "Nucleus is up to date.";
      return;
    }
    message.textContent = `Update available · ${update.latest}`;
    action.textContent = `Update ${update.channel}`;
    action.onclick = () => install(update);
  } catch {
    message.textContent = "Couldn’t check GitHub for updates. Try again shortly.";
    action.textContent = "Check again";
    action.onclick = checkUpdates;
  }
  action.hidden = false;
}

async function install({ channel, latest, managed, container }) {
  if (!managed) {
    action.hidden = true;
    if (container) {
      const tag = channel === "Nightly" ? "nightly" : "latest";
      message.textContent = `Pull ghcr.io/0libote/nucleus:${tag} and recreate the container with the same data volume.`;
    } else if (channel === "Main") {
      message.textContent =
        "Run git pull --ff-only on main, rebuild with your existing Cargo options and restart Nucleus.";
    } else {
      const link = document.createElement("a");
      link.href = `https://github.com/0libote/nucleus/releases/tag/${channel === "Nightly" ? "nightly" : latest}`;
      link.textContent = `Download ${latest}`;
      message.replaceChildren(link, ", verify SHA256SUMS and replace the binary before restarting Nucleus.");
    }
    return;
  }
  if (!confirm(`Update to the latest ${channel} build? Nucleus will restart.`)) return;
  action.disabled = true;
  try {
    const response = await fetch("/updates", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(latest),
    });
    if (!response.ok) throw new Error();
    message.textContent = "Update requested. Reload after Nucleus restarts.";
    action.hidden = true;
  } catch {
    message.textContent = "Couldn’t confirm the update. Check the installed build again.";
    action.textContent = "Check again";
    action.onclick = checkUpdates;
    action.disabled = false;
  }
}

checkUpdates();
