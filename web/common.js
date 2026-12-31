"use strict";
// Shared by the form page (app.js) and the result page (result.js).
// No framework. All text from the server is inserted with textContent (no HTML injection).
// Translations live in i18n.js (t(), setLang(), applyI18n()); look (light/dark) in theme.js; design in design/tokens.css + style.css.
const $ = (id) => document.getElementById(id);

// Warnings and errors from the server come as English text plus every language ("..._i18n"):
// show the one the page is in, fall back to English.
const pick = (text, i18n) => (i18n && i18n[LANG]) || text;
const errText = (data) => pick(data.error, data.error_i18n) || t("wrong");

function el(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === "class") e.className = v; else if (k === "text") e.textContent = v; else e.setAttribute(k, v);
  }
  for (const kid of kids) if (kid != null) e.append(kid);
  return e;
}

// ---------------------------------------------------------------- line icons (24 px grid, 1.5 stroke, no emoji)
const ICONS = {
  train: '<rect x="5" y="3" width="14" height="14" rx="3"/><path d="M5 10h14"/><path d="M9 21l1.5-4"/><path d="M15 21l-1.5-4"/><path d="M8.5 13.5h.01"/><path d="M15.5 13.5h.01"/>',
  pin: '<path d="M12 21s-6.5-5.8-6.5-11.5a6.5 6.5 0 0 1 13 0C18.5 15.2 12 21 12 21z"/><circle cx="12" cy="9.5" r="2.25"/>',
  alert: '<path d="M10.3 4.2 2.6 17.5A2 2 0 0 0 4.3 20.5h15.4a2 2 0 0 0 1.7-3L13.7 4.2a2 2 0 0 0-3.4 0z"/><path d="M12 9.5v4"/><path d="M12 17h.01"/>',
  clock: '<circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/>',
  swap: '<path d="M7 4 3 8l4 4"/><path d="M3 8h13"/><path d="m17 12 4 4-4 4"/><path d="M21 16H8"/>',
  calendar: '<rect x="3.5" y="5" width="17" height="15.5" rx="2.5"/><path d="M8 3v4"/><path d="M16 3v4"/><path d="M3.5 10h17"/>',
  download: '<path d="M12 4v11"/><path d="m7.5 10.5 4.5 4.5 4.5-4.5"/><path d="M5 20h14"/>',
  up: '<path d="m6 15 6-6 6 6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  x: '<path d="M6 6l12 12"/><path d="M18 6 6 18"/>',
  plus: '<path d="M12 5v14"/><path d="M5 12h14"/>',
  back: '<path d="M15 5l-7 7 7 7"/>',
  chevron: '<path d="m9 6 6 6-6 6"/>',
  walk: '<circle cx="13" cy="4.5" r="1.5"/><path d="m9 20 2.5-6.5L14 16v4"/><path d="M7.5 11.5 10 8.5l3 1 2 3h2.5"/>',
  text: '<path d="M5 6h14"/><path d="M5 10h14"/><path d="M5 14h10"/><path d="M5 18h7"/>',
};
function svgIcon(name, size) {
  const s = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  s.setAttribute("viewBox", "0 0 24 24");
  s.setAttribute("width", String(size || 18));
  s.setAttribute("height", String(size || 18));
  s.setAttribute("aria-hidden", "true");
  s.setAttribute("class", "ico");
  s.innerHTML = ICONS[name] || "";   // fixed strings from ICONS only, never server text
  return s;
}

// ---------------------------------------------------------------- 24-hour clock helpers
const hm = (iso) => (iso ? iso.slice(11, 16) : "");                       // server times are Zurich local
const minsUntil = (iso) => Math.round((new Date(iso) - Date.now()) / 60000);
const clockNow = () => new Date().toLocaleTimeString("de-CH", { hour: "2-digit", minute: "2-digit", hourCycle: "h23", timeZone: "Europe/Zurich" });
const dateNow = () => new Date().toLocaleDateString(LANG === "de" ? "de-CH" : "en-GB", { weekday: "short", day: "numeric", month: "short", timeZone: "Europe/Zurich" });

// ---------------------------------------------------------------- look: light / dark / like my device
function buildLook() {
  const cap = (s) => s[0].toUpperCase() + s.slice(1);
  $("modes").replaceChildren(...Look.MODES.map((m) => {
    const b = el("button", { type: "button", "data-i18n": "mode" + cap(m), "aria-pressed": String(Look.state.mode === m) });
    b.addEventListener("click", () => {
      Look.setMode(m);
      $("modes").querySelectorAll("button").forEach((x) => x.setAttribute("aria-pressed", String(x === b)));
      $("look").open = false;
    });
    return b;
  }));
  applyI18n($("look"));
}

// A small confirm dialog instead of window.confirm(). Resolves true/false.
function askConfirm(text, okLabel) {
  return new Promise((resolve) => {
    const dlg = $("confirm");
    if (!dlg || !dlg.showModal) { resolve(window.confirm(text)); return; }
    $("confirm-text").textContent = text;
    $("confirm-ok").textContent = okLabel || t("replace");
    const done = (v) => { dlg.close(); resolve(v); };
    $("confirm-ok").onclick = () => done(true);
    $("confirm-cancel").onclick = () => done(false);
    dlg.oncancel = (e) => { e.preventDefault(); done(false); };
    dlg.showModal();
  });
}

// Toast at the bottom ("Saved").
function toast(text) {
  const box = $("toasts");
  if (!box) return;
  const tst = el("div", { class: "toast", role: "status" }, document.createTextNode(text));
  box.replaceChildren(tst);
  setTimeout(() => tst.remove(), 2200);
}

// Language buttons + look menu + reload; onLang runs after the page language changed (to redraw what JS built).
function initChrome(onLang) {
  document.addEventListener("click", (e) => { const l = $("look"); if (l.open && !l.contains(e.target)) l.open = false; });
  document.addEventListener("keydown", (e) => { const l = $("look"); if (e.key === "Escape" && l.open) { l.open = false; l.querySelector("summary").focus(); } });
  setLang(initialLang());
  const rl = document.getElementById("reloadBtn"); if (rl) rl.addEventListener("click", () => location.reload());
  buildLook();
  document.querySelectorAll("[data-lang]").forEach((b) => b.addEventListener("click", () => {
    setLang(b.dataset.lang);
    if (onLang) onLang();
  }));
}

// ---------------------------------------------------------------- 24-hour times and dates as plain text
// "830" -> "08:30", "8" -> "08:00", "8.30" -> "08:30". "" stays "", nonsense gives null.
function normTime(raw) {
  const s = String(raw || "").trim();
  if (!s) return "";
  let h, m;
  let hit = s.match(/^(\d{1,2})\s*[:.hH]\s*(\d{1,2})?$/);
  if (hit) { h = +hit[1]; m = hit[2] === undefined ? 0 : +hit[2]; }
  else if ((hit = s.match(/^(\d{1,2})$/))) { h = +hit[1]; m = 0; }
  else if ((hit = s.match(/^(\d)(\d{2})$/)) || (hit = s.match(/^(\d{2})(\d{2})$/))) { h = +hit[1]; m = +hit[2]; }
  else return null;
  if (h > 23 || m > 59) return null;
  return String(h).padStart(2, "0") + ":" + String(m).padStart(2, "0");
}
function bindTime(input) {
  input.setAttribute("inputmode", "numeric");
  input.setAttribute("maxlength", "5");
  input.setAttribute("autocomplete", "off");
  input.setAttribute("placeholder", "08:30");
  input.addEventListener("input", () => {
    if (/^\d{4}$/.test(input.value)) input.value = input.value.slice(0, 2) + ":" + input.value.slice(2);
    input.removeAttribute("aria-invalid");
  });
  input.addEventListener("blur", () => {
    const n = normTime(input.value);
    if (n === null) input.setAttribute("aria-invalid", "true"); else input.value = n;
  });
}

// "14.11.2026" (also 14/11/2026 or 2026-11-14) -> "2026-11-14"; "" -> ""; nonsense -> null
function parseDate(raw) {
  const s = String(raw || "").trim();
  if (!s) return "";
  let y, mo, d, hit;
  if ((hit = s.match(/^(\d{1,2})[./-](\d{1,2})[./-](\d{4})$/))) { d = +hit[1]; mo = +hit[2]; y = +hit[3]; }
  else if ((hit = s.match(/^(\d{4})-(\d{1,2})-(\d{1,2})$/))) { y = +hit[1]; mo = +hit[2]; d = +hit[3]; }
  else return null;
  const probe = new Date(Date.UTC(y, mo - 1, d));
  if (probe.getUTCFullYear() !== y || probe.getUTCMonth() !== mo - 1 || probe.getUTCDate() !== d) return null;
  return `${y}-${String(mo).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
}
function fmtDate(iso) {
  const m = String(iso || "").match(/^(\d{4})-(\d{2})-(\d{2})$/);
  return m ? `${m[3]}.${m[2]}.${m[1]}` : "";
}
function addDays(iso, n) {
  const [y, m, d] = iso.split("-").map(Number);
  const x = new Date(Date.UTC(y, m - 1, d + n));
  return x.toISOString().slice(0, 10);
}
function weekdayName(iso) {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d)).toLocaleDateString(LANG, { weekday: "long", timeZone: "UTC" });
}
