"use strict";
// Loaded in <head> so light or dark is right before the page is painted.
// Look: design/tokens.css: dark is the default; light sets <html data-theme="light">.
// "auto" follows the device, or forced light/dark. Remembered in localStorage; if that is blocked we follow the device.
const Look = (() => {
  const MODES = ["auto", "light", "dark"];
  const root = document.documentElement;
  const media = window.matchMedia ? window.matchMedia("(prefers-color-scheme: light)") : null;

  function read() {
    try {
      const v = localStorage.getItem("mode");
      if (MODES.includes(v)) return v;
    } catch { /* storage blocked: fine */ }
    return "auto";
  }
  const state = { mode: read() };

  function apply() {
    const light = state.mode === "light" || (state.mode === "auto" && !!media && media.matches);
    root.dataset.theme = light ? "light" : "dark";
    const meta = document.querySelector('meta[name="theme-color"]');
    if (meta) meta.content = light ? "#f5f5f3" : "#0a0b0d";
  }
  apply();
  if (media && media.addEventListener) media.addEventListener("change", () => { if (state.mode === "auto") apply(); });

  return {
    MODES, state,
    setMode(mode) {
      if (!MODES.includes(mode)) return;
      state.mode = mode;
      try { localStorage.setItem("mode", mode); } catch { /* ignore */ }
      apply();
    },
  };
})();

// Reload when the app is reopened after being hidden for a while (iOS home-screen apps freeze).
(function(){var t=Date.now();document.addEventListener('visibilitychange',function(){if(document.hidden){t=Date.now()}else if(Date.now()-t>5000){location.reload()}})})();
