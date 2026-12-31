window.applyAppearance = () => {
  let theme, background;
  try {
    background = localStorage.getItem("nucleusBackground");
    theme = localStorage.getItem("nucleusTheme");
  } catch {
    // Storage can be denied in a private or embedded context.
  }
  if (theme !== "light" && theme !== "dark") {
    theme = matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light";
  }
  document.documentElement.dataset.theme = theme;
  document.documentElement.dataset.background = [
    "aurora",
    "sunset",
    "orbit",
    "dots",
    "plain",
  ].includes(background)
    ? background
    : "wallpaper";
};
window.applyAppearance();
window.addEventListener("storage", window.applyAppearance);
window.addEventListener("pageshow", window.applyAppearance);
matchMedia("(prefers-color-scheme: dark)").addEventListener(
  "change",
  window.applyAppearance,
);
if (document.documentElement.dataset.background === "wallpaper") {
  const theme = document.documentElement.dataset.theme;
  const wallpaper = document.createElement("link");
  wallpaper.rel = "preload";
  wallpaper.as = "image";
  wallpaper.fetchPriority = "low";
  wallpaper.href = theme === "dark" ? "/Night.webp" : "/Day.webp";
  document.head.append(wallpaper);
}
// Native customizable selects keep form, keyboard and touch behavior for dynamic fields too.
if (
  CSS.supports("appearance", "base-select") &&
  CSS.supports("selector(select::picker(select))")
) {
  document.documentElement.classList.add("orbit-pickers");
}
