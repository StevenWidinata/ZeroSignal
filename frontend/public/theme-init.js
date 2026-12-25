// Apply the saved/system theme before paint (no flash). Mirrors store/theme.ts.
// A file, not an inline script, so the Content-Security-Policy can stay script-src 'self'.
(function () {
  var t;
  try { t = localStorage.getItem("arcade_theme"); } catch (e) {}
  if (t !== "light" && t !== "dark") {
    t = window.matchMedia && window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  }
  document.documentElement.dataset.theme = t;
  document.documentElement.style.colorScheme = t;
})();
