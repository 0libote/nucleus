(() => {
  let theme;
  try {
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
  const wallpaper = document.createElement("link");
  wallpaper.rel = "preload";
  wallpaper.as = "image";
  wallpaper.fetchPriority = "low";
  wallpaper.href = theme === "dark" ? "/Night.webp" : "/Day.webp";
  document.head.append(wallpaper);
})();
// Native customizable selects keep form, keyboard and touch behavior for dynamic fields too.
if (
  CSS.supports("appearance", "base-select") &&
  CSS.supports("selector(select::picker(select))")
) {
  document.documentElement.classList.add("orbit-pickers");
}
