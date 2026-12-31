"use strict";
// Result page: draws the answer the form page stored in sessionStorage ("tripResult").
// /result?last=1 (from the "Today's trip" tile) loads the last plan from the server instead.
let lastData = null;         // so it can be drawn again after a language switch
let liveToday = null;        // today's trip from /api/live, when it is this plan

let tripDay = "";
const dayTag = (iso) => (iso.slice(0, 10) > tripDay ? t("day1") : "");
const mins = (m) => (m >= 60 ? `${Math.floor(m / 60)} ${t("h")} ${String(m % 60).padStart(2, "0")} ${t("min")}` : `${m} ${t("min")}`);
const diff = (a, b) => Math.round((new Date(a) - new Date(b)) / 60000);
const changes = (n) => (n === 0 ? t("changesNone") : t("changesN", { n }));
const heading = (text) => el("h2", { class: "sec__title", text });

function delayBadge(m) {
  if (!m) return null;
  return el("span", { class: m > 0 ? "late" : "muted", text: " " + (m > 0 ? t("late", { m }) : t("early", { m: -m })) });
}

// p = a plan object (the main plan or one alternative); minTransfer comes from the form options.
function renderLeg(p, minTransfer, i) {
  const leg = p.legs[i];
  const first = leg.rides[0], last = leg.rides[leg.rides.length - 1];
  const title = t("leg", { n: i + 1, a: leg.from, b: leg.to });
  const card = el("article", { class: "leg", "aria-label": title });
  const head = el("div", { class: "leg__head" },
    el("h3", { class: "leg__name", text: title }),
    first ? el("p", { class: "leg__meta num", text: `${hm(first.dep)} – ${hm(last.arr)}${dayTag(last.arr)}, ${mins(diff(last.arr, first.dep))}, ${changes(leg.transfers.length)}` }) : null);
  card.append(head);
  const list = el("ol", { class: "rides" });
  leg.rides.forEach((r, k) => {
    if (k > 0 && leg.transfers[k - 1]) {
      const tr = leg.transfers[k - 1];
      const tight = tr && tr.min < minTransfer;
      list.append(el("li", { class: "transfer" + (tight ? " tight" : "") }, svgIcon("walk", 16),
        el("span", { text: tr ? t("changeAt", { stop: tr.stop, min: tr.min }) + (tight ? " " + t("tight") : "") : "" })));
    }
    const ride = el("li", { class: "ride" });
    ride.append(el("div", { class: "ride__line" }, el("span", { class: "tag", text: r.line || "?" }),
      el("span", { class: "muted", text: r.direction ? `${t("to")} ${r.direction}` : "" })));
    const dep = el("div", { class: "ride__stop" }, el("span", { class: "ride__time num", text: hm(r.dep) }),
      el("span", { class: "ride__place", text: r.from }),
      r.dep_platform ? el("span", { class: "ride__plat meta", text: `${t("platform")} ${r.dep_platform}` }) : null);
    const badge = delayBadge(r.dep_delay_min);
    if (badge) dep.append(badge);
    const arr = el("div", { class: "ride__stop" }, el("span", { class: "ride__time num", text: hm(r.arr) + (r.arr ? dayTag(r.arr) : "") }),
      el("span", { class: "ride__place", text: r.to }),
      r.arr_platform ? el("span", { class: "ride__plat meta", text: `${t("platform")} ${r.arr_platform}` }) : null);
    ride.append(dep, arr);
    list.append(ride);
  });
  card.append(list);
  return card;
}

function renderStay(v) {
  const box = el("div", { class: "stay", role: "group", "aria-label": t("stayAt", { p: v.place }) });
  box.append(svgIcon("pin", 18), el("div", {},
    el("strong", { text: t("stayAt", { p: v.place }).replace(/:\s*$/, "") }),
    el("div", { class: "muted num", text: `${hm(v.arrive)} – ${hm(v.leave)}, ${t("stayDetail", { total: mins(v.total_min), usable: mins(v.usable_min), asked: v.asked_min })}` })));
  return box;
}

function renderLegsAndStays(p, minTransfer, into) {
  p.legs.forEach((_, i) => {
    into.append(renderLeg(p, minTransfer, i));
    if (p.visits[i]) into.append(renderStay(p.visits[i]));
  });
}

// "Leave in 12 min" strip when this plan is today's trip (data from /api/live, countdown kept locally).
function liveStrip() {
  const td = liveToday;
  if (!td || !td.ride) return null;
  const r = td.ride;
  const m = Math.max(0, minsUntil(r.dep));
  const strip = el("div", { class: "live-strip", id: "live-strip" });
  const lead = m < 90 ? `${td.state === "before" ? t("leaveIn") : t("nextRide")} ${m} ${t("min")}` : `${t("leavesAt")} ${hm(r.dep)}`;
  strip.append(el("strong", { class: "num", text: lead }));
  const bits = [t("rideFrom", { line: r.line || "?", from: r.from, t: hm(r.dep) })];
  if (r.platform) bits.push(`${t("platform")} ${r.platform}`);
  strip.append(el("span", { class: "muted", text: bits.join(", ") }));
  const st = r.delay_min > 0 ? ["warn", t("lateShort", { m: r.delay_min })] : [r.live ? "ok" : "info", r.live ? t("onTime") : t("liveStrip")];
  strip.append(el("span", { class: "state state--" + st[0] }, el("i", { "aria-hidden": "true" }), el("span", { text: st[1] })));
  return strip;
}

function render(data) {
  lastData = data;
  tripDay = (data.spec.date || "");
  const minT = data.spec.options.min_transfer_min;
  const out = $("out");
  out.replaceChildren();
  const p = data.plan;
  if (p.start) {
    const s = el("section", { class: "summary", "aria-label": t("result") });
    s.append(el("p", { class: "summary__date", text: `${weekdayName(tripDay)} ${fmtDate(tripDay)}` }),
      el("p", { class: "summary__times num", text: `${hm(p.start)} → ${hm(p.end)}${dayTag(p.end)}` }),
      el("p", { class: "summary__route", text: p.waypoints.join(" → ") }),
      el("p", { class: "muted", text: t("total", { total: mins(p.total_min), stay: mins(p.stay_min), tr: changes(p.transfers) }) + (p.complete ? "" : t("incomplete")) }));
    const strip = liveStrip();
    if (strip) s.append(strip);
    s.append(el("span", { class: "strip-slot", hidden: "" }));
    if (!data.swapped) {
      s.append(el("div", { class: "downloads" },
        el("a", { class: "btn", href: `/api/ics/${data.id}`, download: "trip.ics" }, svgIcon("calendar", 16), document.createTextNode(t("dlIcs"))),
        el("a", { class: "btn btn--quiet", href: `/api/json/${data.id}`, download: "trip.json" }, svgIcon("download", 16), document.createTextNode(t("dlJson")))));
    }
    out.append(s);
  }
  if (p.warnings.length) {
    const ul = el("ul", { class: "warnings", "aria-label": t("warnings") });
    p.warnings.forEach((w, i) => {
      const li = el("li", {}, el("i", { "aria-hidden": "true" }), el("span", { text: pick(w, (p.warnings_i18n || [])[i]) }));
      if ((p.warning_codes || [])[i] === "walk_short") {
        const b = el("button", { type: "button", class: "btn notok", text: t("notOk") });
        b.addEventListener("click", () => notOk(data));
        li.append(el("div", { class: "notok-row" }, b, el("span", { class: "muted", id: "notok-msg", role: "status" })));
      }
      ul.append(li);
    });
    out.append(el("section", { class: "sec" }, heading(t("warnings")), ul));
  }
  const legs = el("section", { class: "sec timeline" });
  renderLegsAndStays(p, minT, legs);
  out.append(legs);
  if (p.alternatives.length) {
    const sec = el("section", { class: "sec" }, heading(t("alts")));
    const list = el("div", { class: "alts" });
    p.alternatives.forEach((a, n) => {
      const det = el("details", { class: "alt" }, el("summary", {},
        el("span", { class: "num", text: `${t("altN", { n: n + 1 })}${hm(a.start)} → ${hm(a.end)}${dayTag(a.end)}, ${changes(a.transfers)}` }),
        svgIcon("down", 16)));
      const body = el("div", { class: "alt__body" });
      renderLegsAndStays(a.plan, minT, body);
      det.append(body);
      list.append(det);
    });
    sec.append(list);
    out.append(sec);
  }
  if (data.costs) {
    const ul = el("ul", { class: "plain" });
    data.costs.forEach((c) => ul.append(el("li", { class: "prow", text: c.minutes == null ? t("noBetter", { p: c.place }) :
      t(c.kind === "earlier start" ? "costEarlier" : "costLater", { p: c.place, m: c.minutes }) })));
    out.append(el("section", { class: "sec" }, heading(t("costsH")), ul));
  }
  if (data.stay_options) {
    const sec = el("section", { class: "sec" }, heading(t("stayOptsH")));
    data.stay_options.forEach((s) => {
      const ul = el("ul", { class: "plain", "aria-label": `${t("stayOptsH")}: ${s.place}` });
      ul.append(el("li", { class: "prow prow--head", text: s.place }));
      s.options.forEach((o) => ul.append(el("li", { class: "prow num" + (o.chosen ? " chosen" : ""), text: `${hm(o.dep)} ${o.line} → ${t("arrives")} ${hm(o.arr)}${dayTag(o.arr)}: ${t("minAtStop", { n: o.stay_min })}${o.chosen ? "  " + t("planned") : ""}` })));
      if (!s.options.length) ul.append(el("li", { class: "prow", text: t("noFurther") }));
      sec.append(ul);
    });
    out.append(sec);
  }
  if (!data.swapped) out.append(el("details", { class: "more plain-text" }, el("summary", {}, el("span", { text: t("plain") }), svgIcon("down", 16)), el("pre", { class: "text", text: data.text })));
  if (data.requests_used) out.append(el("p", { class: "meta", text: t("requests", { n: data.requests_used }) }));
}

// "Not OK": swap in the first other option that has enough walking time; the old plan joins the list of options.
function notOk(data) {
  const alts = data.plan.alternatives;
  const idx = alts.findIndex((a) => !(a.plan.warning_codes || []).includes("walk_short"));
  if (idx < 0) { $("notok-msg").textContent = t("noWalkAlt"); return; }
  const { alternatives, ...oldPlan } = data.plan;
  const old = { start: oldPlan.start, end: oldPlan.end, transfers: oldPlan.transfers, plan: oldPlan };
  const rest = alts.filter((_, i) => i !== idx);
  const next = { ...data, swapped: true, plan: { ...alts[idx].plan, alternatives: [old, ...rest] } };
  try { sessionStorage.setItem("tripResult", JSON.stringify(next)); } catch { /* still shown */ }
  render(next);
  window.scrollTo({ top: 0, behavior: "smooth" });
}

function show() {
  if (lastData) { render(lastData); return; }
  const e = $("error");
  e.hidden = false;
  e.textContent = t("nothingYet");
}

async function loadLiveToday() {
  if (!lastData || !lastData.plan.start || lastData.swapped) return;
  try {
    const r = await fetch("/api/live");
    if (!r.ok) return;
    const td = (await r.json()).today;
    liveToday = td && td.result_id === lastData.id ? td : null;
    updateStrip();
  } catch { /* the plan is still shown */ }
}

// Only the strip is redrawn (open details and scroll position stay as they are).
function updateStrip() {
  const fresh = liveStrip(), old = $("live-strip");
  if (old && fresh) old.replaceWith(fresh);
  else if (old) old.remove();
  else if (fresh) { const slot = document.querySelector(".strip-slot"); if (slot) slot.before(fresh); }
}

async function start() {
  initChrome(show);
  const wantLast = new URLSearchParams(location.search).has("last");
  if (!wantLast) {
    try { lastData = JSON.parse(sessionStorage.getItem("tripResult") || "null"); } catch { lastData = null; }
  }
  if (!lastData) {
    try {
      const r = await fetch("/api/last-result");
      if (r.ok) lastData = await r.json();
    } catch { /* shows "no result yet" */ }
  }
  show();
  $("result").focus({ preventScroll: true });
  await loadLiveToday();
  setInterval(updateStrip, 15000);                                                       // countdown, no request
  setInterval(() => { if (!document.hidden) loadLiveToday(); }, 120000);
}
start();
