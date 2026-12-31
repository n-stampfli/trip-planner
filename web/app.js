"use strict";
// Form page. Shared helpers are in common.js, texts in i18n.js, look in theme.js, design/tokens.css and style.css.
// When a plan is ready the answer is stored in sessionStorage and the browser goes to /result.
const DEBOUNCE_MS = 450;     // wait for a typing pause before asking for place suggestions
let MIN_QUERY = 3;           // overwritten from /api/status
let TODAY = "";              // overwritten from /api/status
const placeCache = new Map();
let lastError = null;        // last error answer from the server, so it can be shown again in the other language

// ---------------------------------------------------------------- place autocomplete (debounced)
const timers = new WeakMap();
function attachAutocomplete(input) {
  input.addEventListener("input", () => {
    clearTimeout(timers.get(input));
    const q = input.value.trim();
    if (q.length < MIN_QUERY) return;
    timers.set(input, setTimeout(() => suggest(q), DEBOUNCE_MS));
  });
}
async function suggest(q) {
  const key = q.toLowerCase();
  let names = placeCache.get(key);
  if (!names) {
    try {
      const r = await fetch("/api/places?q=" + encodeURIComponent(q));
      if (!r.ok) return;
      names = (await r.json()).places.map((p) => p.name);
      placeCache.set(key, names);
    } catch { return; }
  }
  const list = $("places-list");
  list.replaceChildren(...names.map((n) => el("option", { value: n })));
}

// ---------------------------------------------------------------- day: a drop-down with the next 60 days
function dayLabel(iso) {
  const [y, m, d] = iso.split("-").map(Number);
  const wd = new Date(Date.UTC(y, m - 1, d)).toLocaleDateString(LANG, { weekday: "short", timeZone: "UTC" });
  const tag = iso === TODAY ? ", " + t("today") : iso === addDays(TODAY, 1) ? ", " + t("tomorrow") : "";
  return `${wd} ${fmtDate(iso).slice(0, 6)}${tag}`;
}
function buildDays(keep) {
  const sel = $("date");
  const chosen = keep || sel.value || TODAY;
  const days = TODAY ? Array.from({ length: 60 }, (_, i) => addDays(TODAY, i)) : [];
  if (chosen && !days.includes(chosen)) days.push(chosen);        // a saved trip from another day
  days.sort();
  sel.replaceChildren(...days.map((iso) => el("option", { value: iso, text: dayLabel(iso) + (iso.slice(0, 4) !== TODAY.slice(0, 4) ? " " + iso.slice(0, 4) : "") })));
  if (chosen) sel.value = chosen;
}
const setDate = (iso) => buildDays(iso);

// ---------------------------------------------------------------- stops
function addStop(data) {
  const d = Object.assign({ place: "", stay_min: 0, walk_buffer_min: 5, fixed_arrival: "" }, data || {});
  const li = el("li", { class: "stop" });
  const head = el("div", { class: "stop-head" }, el("span", { class: "stop-dot", "aria-hidden": "true" }), el("strong", { class: "stop-title" }));
  const tools = el("span", { class: "stop-tools" });
  for (const [key, ico, fn] of [["up", "up", () => move(li, -1)], ["down", "down", () => move(li, 1)], ["remove", "x", () => { li.remove(); renumber(); }]]) {
    const b = el("button", { type: "button", class: "icon-btn icon-btn--sm", "data-action": key }, svgIcon(ico, 16));
    b.addEventListener("click", fn);
    tools.append(b);
  }
  head.append(tools);
  const mk = (cls, labelKey, type, value, extra) => {
    const id = "f" + Math.random().toString(36).slice(2);
    const input = el("input", Object.assign({ id, type, class: "input " + cls, autocomplete: "off" }, extra || {}));
    input.value = value ?? "";
    return [el("div", { class: "field" + (cls === "s-place" ? " wide" : "") }, el("label", { for: id, "data-i18n": labelKey }), input), input];
  };
  const [fPlace, iPlace] = mk("s-place", "stopPlace", "text", d.place, { list: "places-list", "data-i18n-ph": "ph2" });
  const [fStay, ] = mk("s-stay num", "stay", "number", d.stay_min, { min: "0", max: "600" });
  const [fWalk, ] = mk("s-walk num", "walk", "number", d.walk_buffer_min, { min: "0", max: "60" });
  const [fFixed, iFixed] = mk("s-fixed num", "fixed", "text", d.fixed_arrival || "");
  bindTime(iFixed);
  attachAutocomplete(iPlace);
  li.append(head, el("div", { class: "grid stop-grid" }, fPlace, fStay, fWalk, fFixed));
  $("stops").append(li);
  renumber();
  applyI18n(li);
  return li;
}
function move(li, dir) {
  const sib = dir < 0 ? li.previousElementSibling : li.nextElementSibling;
  if (!sib) return;
  dir < 0 ? sib.before(li) : sib.after(li);
  renumber();
}
function renumber() {
  [...$("stops").children].forEach((li, i) => {
    const title = li.querySelector(".stop-title");
    title.dataset.n = String(i + 1);
    const isLast = i === $("stops").children.length - 1;
    li.classList.toggle("final", isLast);
    title.dataset.i18n = isLast ? "finalStop" : "stopN";
    title.textContent = isLast ? t("finalStop") : t("stopN", { n: i + 1 });
    li.querySelectorAll(".stop-tools button").forEach((b) => {
      const label = { up: "moveUp", down: "moveDown", remove: "remove" }[b.dataset.action];
      b.setAttribute("aria-label", t(label) + " – " + t("stopN", { n: i + 1 }));
      b.title = t(label);
    });
  });
}

// ---------------------------------------------------------------- form <-> trip data
// Returns { body, missing }: body is what the server expects, missing lists what the person still has to fix.
function readForm() {
  const val = (id) => $(id).value.trim();
  const num = (v, dflt) => (v === "" ? dflt : Number(v));
  const missing = [];
  const date = parseDate($("date").value);
  if (!date) missing.push(t("fDate"));
  const depart = normTime($("depart-after").value);
  if (!depart) missing.push(t("fTime"));
  const items = [...$("stops").children];
  const stops = items.slice(0, -1).map((li) => {
    const fixed = normTime(li.querySelector(".s-fixed").value);
    if (fixed === null) missing.push(t("fFixed"));
    return {
      place: li.querySelector(".s-place").value.trim(),
      stay_min: num(li.querySelector(".s-stay").value, 0),
      walk_buffer_min: num(li.querySelector(".s-walk").value, 0),
      fixed_arrival: fixed || null,
    };
  });
  if (!val("start-place")) missing.push(t("fStart"));
  const last = items[items.length - 1];
  const endPlace = last ? last.querySelector(".s-place").value.trim() : "";
  if (!endPlace) missing.push(t("fEnd"));
  const body = {
    date: date || "",
    start: { place: val("start-place"), depart_after: depart || null },
    stops,
    end: { place: endPlace, arrive_by: null },
    options: { min_transfer_min: num(val("min-transfer"), 4), max_transfers: num(val("max-transfers"), 3), optimize_order: $("optimize").checked },
    costs: $("costs").checked,
    stay_options: $("stay-opts").checked,
  };
  return { body, missing: [...new Set(missing)] };
}
function fillForm(t0) {
  setDate(t0.date || "");
  $("start-place").value = t0.start.place || "";
  $("depart-after").value = t0.start.depart_after || "";
  $("min-transfer").value = t0.options.min_transfer_min;
  $("max-transfers").value = t0.options.max_transfers ?? "";
  $("optimize").checked = !!t0.options.optimize_order;
  $("stops").replaceChildren();
  [...(t0.stops || []), { place: t0.end.place || "" }].forEach(addStop);
}

function showError(msg) {
  const e = $("error");
  e.hidden = !msg;
  e.textContent = msg || "";
  if (msg) e.scrollIntoView({ behavior: "smooth", block: "center" });
}

// ---------------------------------------------------------------- actions
async function plan(ev) {
  ev.preventDefault();
  const { body, missing } = readForm();
  if (missing.length) { lastError = null; showError(t("fillIn", { list: missing.join(", ") })); return; }
  const btn = $("plan-btn");
  btn.disabled = true;
  $("busy").replaceChildren(el("span", { class: "spinner", "aria-hidden": "true" }), document.createTextNode(t("busy")));
  showError("");
  try {
    const r = await fetch("/api/plan", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
    const data = await r.json();
    if (!r.ok) { lastError = data; showError(errText(data)); return; }
    lastError = null;
    try { sessionStorage.setItem("tripResult", JSON.stringify(data)); }
    catch { showError(t("storageBlocked")); return; }
    location.href = "/result";
    return;                                   // leave the button disabled until the new page is there
  } catch {
    lastError = null;
    showError(t("unreachable"));
  }
  btn.disabled = false;
  $("busy").textContent = "";
}

async function refreshSaved(select) {
  const sel = $("saved");
  const names = (await (await fetch("/api/trips")).json()).trips;
  [...sel.options].slice(1).forEach((o) => o.remove());
  names.forEach((n) => sel.append(el("option", { value: n, text: n })));
  if (select) sel.value = select;
}

async function saveTrip(overwrite) {
  const msg = $("save-msg");
  const name = $("save-name").value.trim();
  if (!name) { msg.textContent = t("saveNeedName"); return; }
  const body = readForm().body;
  delete body.costs;
  delete body.stay_options;
  body.name = name;
  if (overwrite) body.overwrite = true;
  try {
    const r = await fetch("/api/trips", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
    const data = await r.json();
    if (r.status === 409) {
      if (await askConfirm(t("saveExists", { name }), t("replace"))) await saveTrip(true); else msg.textContent = "";
      return;
    }
    if (!r.ok) { msg.textContent = errText(data); return; }
    msg.textContent = "";
    toast(t("saved", { file: data.saved }));
    await refreshSaved(data.saved);
    loadLive();
  } catch {
    msg.textContent = t("unreachable");
  }
}

function onLang() {
  renumber();
  buildDays();
  if (lastError) showError(errText(lastError));
  tick();
  if (liveData) drawLive(liveData);
  else if (liveFailed) drawLead(null);
  if (liveFailed) $("board-error").textContent = t("boardErr");
}

// ---------------------------------------------------------------- live: the lead number and the list of saved trips
// Data from /api/live (the server caches timetable answers for 2 minutes). Refreshed every 2 minutes while
// the page is visible; the "leave in" countdown and the clock update locally without asking the server.
// The lead block shows ONE big number: today's "leave in", else the next departure of all saved trips.
const LIVE_EVERY_MS = 120000;
let liveData = null, liveBusy = false, liveFailed = false;
let selectedTrip = "";       // saved trip that is loaded in the form (marked in the list)

// State as a dot plus a word (never a coloured fill).
function stateOf(delay, notices) {
  if (delay > 0) return { kind: "warn", text: t("lateShort", { m: delay }) };
  if (notices && notices.length) return { kind: "warn", text: t("disruption") };
  return { kind: "ok", text: t("onTime") };
}
function setState(node, st) {
  node.hidden = !st;
  if (!st) return;
  node.className = "state state--" + st.kind;
  node.replaceChildren(el("i", { "aria-hidden": "true" }), el("span", { text: st.text }));
}

function loadTripIntoForm(name) {
  const sel = $("saved");
  sel.value = name;
  sel.dispatchEvent(new Event("change"));
  $("trip-form").scrollIntoView({ behavior: "smooth", block: "start" });
}

// value null = nothing to show (empty, offline): the big number is left out, the line below says what to do.
function setLead(label, value, unit) {
  $("lead-label").textContent = label;
  const v = $("lead-value");
  v.classList.remove("is-waiting");
  v.hidden = value == null;
  v.replaceChildren(document.createTextNode(value || ""), unit ? el("small", { text: unit }) : "");
}

function drawLead(data) {
  const line = $("status-line"), line2 = $("lead-line2"), state = $("lead-state"), note = $("today-notice");
  line.removeAttribute("data-i18n");
  line2.hidden = true; note.hidden = true;
  setState(state, null);
  const td = data && data.today;
  $("today-actions").hidden = !td;
  if (!data) {                                                    // first answer failed: offline / server down
    setLead(t("boardErrShort"), null);
    line.textContent = t("boardErr");
    return;
  }
  if (td) {
    const r = td.ride;
    const last = td.waypoints[td.waypoints.length - 1] || "";
    line2.hidden = false;
    line2.textContent = t("arriveAt", { p: last, t: hm(td.end) });
    if (!r) {
      setLead(`${t("todayH")}: ${t("onTheWay")}`, hm(td.end));
      line.textContent = t("arriveAt", { p: last, t: hm(td.end) });
      line2.hidden = true;
      return;
    }
    const m = Math.max(0, minsUntil(r.dep));
    if (m < 90) setLead(`${t("todayH")}: ${td.state === "before" ? t("leaveIn") : t("nextRide")}`, String(m), t("min"));
    else setLead(`${t("todayH")}: ${t("leavesAt")}`, hm(r.dep));
    const bits = [t("rideFrom", { line: r.line || "?", from: r.from, t: hm(r.dep) })];
    if (r.platform) bits.push(t("platform") + " " + r.platform);
    line.textContent = bits.join(", ");
    setState(state, stateOf(r.delay_min, r.notices));
    note.hidden = !(r.notices && r.notices.length);
    note.textContent = (r.notices || []).join(" ");
    return;
  }
  if (!data.trips.length) {
    setLead(t("statusNoTrips"), null);
    line.textContent = t("leadEmpty");
    return;
  }
  const ok = data.trips.filter((x) => !x.error && x.departures && x.departures.length)
    .sort((a, b) => (a.departures[0].dep < b.departures[0].dep ? -1 : 1));
  if (!ok.length) {
    setLead(t("leadNext"), null);
    line.textContent = t("noDeps");
    return;
  }
  const first = ok[0], d0 = first.departures[0];
  setLead(t("leadNext"), hm(d0.dep));
  let text = t("leadNextLine", { line: d0.line || "?", from: first.from, to: first.to });
  if (d0.platform) text += ", " + t("platform") + " " + d0.platform;
  line.textContent = text;
  const late = ok.filter((x) => x.departures[0].delay_min > 0 || (x.notices && x.notices.length)).length;
  setState(state, late ? { kind: "warn", text: t("statusDelays", { n: late }) } : { kind: "ok", text: t("statusNoDelays") });
}

function drawBoard(trips) {
  const ul = $("board");
  $("board-empty").hidden = trips.length > 0;
  ul.hidden = trips.length === 0;
  ul.replaceChildren(...trips.map((tr) => {
    const chosen = tr.name === selectedTrip;
    const li = el("li", { class: "row" + (chosen ? " is-selected" : "") });
    const main = el("button", { type: "button", class: "row__main", "aria-label": t("loadTrip", { name: tr.label }) },
      el("span", { class: "row__name", text: tr.label }),
      el("span", { class: "row__route", text: tr.error ? t("wrong") : `${tr.from} → ${tr.to}` }));
    if (chosen) main.setAttribute("aria-current", "true");
    main.addEventListener("click", () => loadTripIntoForm(tr.name));
    li.append(main);
    const side = el("div", { class: "row__side" });
    if (tr.error) {
      side.append(el("span", { class: "state state--danger" }, el("i", { "aria-hidden": "true" }), el("span", { text: t("noDeps") })));
    } else if (!tr.departures.length) {
      side.append(el("span", { class: "row__none", text: t("noDeps") }));
    } else {
      const d0 = tr.departures[0];
      const top = el("time", { class: "row__time" }, document.createTextNode(hm(d0.dep)));
      if (d0.delay_min > 0) top.append(el("span", { class: "late", text: " " + t("lateShort", { m: d0.delay_min }) }));
      const meta = el("span", { class: "row__meta meta" }, el("span", { class: "tag", text: d0.line || "?" }));
      if (d0.platform) meta.append(el("span", { text: t("plat", { p: d0.platform }) }));
      if (tr.departures[1]) meta.append(el("span", { text: t("then", { t: hm(tr.departures[1].dep) }) }));
      side.append(top, meta);
    }
    li.append(side);
    if (tr.age_seconds != null) {
      const age = Math.floor(tr.age_seconds / 60);
      const stamp = t("boardUpdated", { t: hm(tr.updated) });
      li.append(el("p", { class: "meta row__notice", text: stamp + " · " + age + " " + t("min") }));
    }
    if (!tr.error && tr.notices && tr.notices.length) {
      li.append(el("p", { class: "notice row__notice" }, svgIcon("alert", 14), el("span", { text: tr.notices[0] })));
    }
    return li;
  }));
}

// Arrow keys move through the list, Enter (a button) loads the trip.
function bindListKeys() {
  $("board").addEventListener("keydown", (e) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const btns = [...$("board").querySelectorAll(".row__main")];
    const i = btns.indexOf(document.activeElement);
    if (i < 0) return;
    e.preventDefault();
    const next = btns[Math.min(btns.length - 1, Math.max(0, i + (e.key === "ArrowDown" ? 1 : -1)))];
    next.focus();
  });
}

function drawLive(data) {
  drawLead(data);
  drawBoard(data.trips);
  const upd = (data.trips.find((x) => x.updated) || {}).updated;
  $("board-updated").textContent = upd ? t("boardUpdated", { t: hm(upd) }) : "";
}

async function loadLive() {
  if (liveBusy) return;
  liveBusy = true;
  try {
    const r = await fetch("/api/live");
    if (!r.ok) throw new Error(String(r.status));
    liveData = await r.json();
    liveFailed = false;
    $("board-error").hidden = true;
    drawLive(liveData);
  } catch {
    liveFailed = true;
    $("board-error").hidden = false;
    $("board-error").textContent = t("boardErr");
    if (!liveData) { $("board").replaceChildren(); drawLead(null); }
  } finally {
    liveBusy = false;
  }
}

function tick() {
  $("clock").textContent = clockNow();
  $("today-date").textContent = dateNow();
  if (liveData && liveData.today) drawLead(liveData);
}

function startLive() {
  loadLive();
  tick();
  setInterval(tick, 15000);
  setInterval(() => { if (!document.hidden) loadLive(); }, LIVE_EVERY_MS);
}


async function init() {
  initChrome(onLang);
  try {
    const st = await (await fetch("/api/status")).json();
    MIN_QUERY = st.min_query || 3;
    $("demo-banner").hidden = !st.demo;
    TODAY = st.today;
  } catch { /* page still works without status */ }
  buildDays(TODAY);
  bindTime($("depart-after"));
  $("depart-after").value = "09:00";
  attachAutocomplete($("start-place"));
  $("add-stop").addEventListener("click", () => addStop().querySelector(".s-place").focus());
  $("trip-form").addEventListener("submit", plan);
  $("save-btn").addEventListener("click", () => saveTrip(false));
  try { await refreshSaved(); } catch { /* ignore */ }
  $("saved").addEventListener("change", async (e) => {
    selectedTrip = e.target.value;
    if (liveData) drawBoard(liveData.trips);
    if (!e.target.value) return;
    const r = await fetch("/api/trips/" + encodeURIComponent(e.target.value));
    const data = await r.json();
    if (!r.ok) { lastError = data; showError(errText(data)); return; }
    fillForm(data);
    $("save-name").value = e.target.value.replace(/\.(ya?ml|json)$/i, "");
  });
  window.addEventListener("pageshow", () => { $("plan-btn").disabled = false; $("busy").textContent = ""; });  // back button
  addStop({ place: "", stay_min: 0, walk_buffer_min: 5 });
  bindListKeys();
  startLive();
}
init();
