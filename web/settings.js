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
