"use strict";
// UI texts in English and German. Texts that come from the planner itself (warnings, error
// messages, the plain text version) come from the server in both languages.
const STRINGS = {
  en: {
    title: "Trip planner", skip: "Skip to the form", reload: "Reload",
    demo: "Demo mode: made-up timetable, so the trains are not real.",
    look: "Light or dark", modeLabel: "Light or dark", modeAuto: "Device", modeLight: "Light", modeDark: "Dark",
    formH: "Plan a trip", savedLabel: "Saved trip", savedPh: "Choose a saved trip…",
    start: "Start", stopsHint: "Add your stops in order. The last one is where you end up.", finalStop: "Final stop", startLbl: "From",
    date: "Day", departAfter: "Leave after", today: "Today", tomorrow: "Tomorrow", saturday: "Saturday", sunday: "Sunday",
    stopsLegend: "Stops", addStop: "Add a stop",
    back: "Change trip", nothingYet: "There is no result yet. Plan a trip first.", storageBlocked: "Your browser blocks storage, so the result cannot be shown on its own page.",
    optimizeHint: "Tries the order of your stops and picks the one that gets you home earliest.",
    costsHint: "Shows how much later you get home because of each stop.",
    stayOptsHint: "Shows which later or earlier trains you could take and how long you would stay then.",
    options: "More options", minTransfer: "Time to change trains (min)", maxTransfers: "Most changes per ride",
    optimize: "Find a better order for my stops", costs: "Show what each stop costs in time",
    stayOpts: "Show other stay times for each stop", moreReq: "(takes a bit longer)", plan: "Find my trip",
    busy: "Looking for connections…", saveAs: "Save this trip as", saveBtn: "Save",
    saveNeedName: "Give your trip a name first.", saved: "Saved as {file}",
    saveExists: "You already have a trip called “{name}”. Replace it?", replace: "Replace", cancel: "Cancel",
    ph1: "e.g. Bern", ph2: "e.g. Zürich HB", stopN: "Stop {n}", up: "Up", down: "Down", remove: "Remove",
    moveUp: "Move up", moveDown: "Move down",
    stopPlace: "Where", stay: "Stay (min)", walk: "Walk to it (min, one way)", fixed: "Be there by",
    result: "Your trip", warnings: "Check these", dlIcs: "Add to calendar", dlJson: "Download data",
    leg: "Ride {n}: {a} → {b}", changesNone: "no changes", changesN: "{n} change(s)", to: "to", platform: "platform",
    changeAt: "Change at {stop}: {min} min", tight: "(tight)", late: "+{m} min late", early: "{m} min early",
    stayAt: "Time at {p}: ", stayDetail: "{total}, {usable} left after walking, you wanted {asked} min",
    total: "{total} in all, {stay} of it at your stops, {tr}", incomplete: " – not finished", day1: " (+1 day)",
    alts: "Other options", altN: "Option {n}: ",
    costsH: "What each stop costs you", noBetter: "{p}: skipping it would not help",
    costLater: "{p}: you get there {m} min later", costEarlier: "{p}: you have to leave {m} min earlier",
    stayOptsH: "Other stay times", planned: "(your plan)", noFurther: "No more connections found",
    arrives: "arrives", minAtStop: "{n} min at the stop", plain: "Plain text", requests: "{n} timetable lookup(s) used",
    footer: "Runs on your own server. The timetable key stays on the server.",
    fillIn: "Still missing: {list}.", fStart: "where you start", fEnd: "at least one stop (the last one is where you end up)", fDate: "the day (like 14.11.2026)", fFixed: "a “be there by” time like 14:30",
    fTime: "a start time like 08:30", unreachable: "The trip planner is not answering. Check the server.",
    wrong: "Something went wrong. Try again.", notOk: "Not OK, show another option", noWalkAlt: "No other option gives you enough walking time.", h: "h", min: "min",
    todayH: "Today's trip", leaveIn: "Leave in", nextRide: "Next ride in", leavesAt: "Leaves at", onTheWay: "On the way",
    arriveAt: "Arrive in {p} at {t}", rideFrom: "{line} from {from} at {t}", openPlan: "Open plan",
    boardH: "Next departures", boardEmpty: "Save a trip and its next departures show up here.",
    boardUpdated: "updated {t}", boardErr: "Timetable not answering. Try Reload in a minute.", boardErrShort: "Offline", leadEmpty: "Plan a trip below and save it. Its next departure then shows here.",
    then: "then {t}", onTime: "On time", lateShort: "+{m} min", disruption: "Disruption", noDeps: "No departures found",
    statusLoading: "Loading departures…", statusNoTrips: "No saved trips yet",
    statusDelays: "{n} delayed", statusNoDelays: "No delays reported", plat: "Pl. {p}",
    leadNext: "Next departure", leadNextLine: "{line} from {from} to {to}", keysHint: "Arrow keys move, Enter loads the trip.",
    loadTrip: "Load {name} into the form", liveStrip: "live",
  },
  de: {
    title: "Reiseplaner", skip: "Zum Formular springen", reload: "Neu laden",
    demo: "Demo-Modus: erfundener Fahrplan, die Züge sind nicht echt.",
    look: "Hell oder dunkel", modeLabel: "Hell oder dunkel", modeAuto: "Gerät", modeLight: "Hell", modeDark: "Dunkel",
    formH: "Reise planen", savedLabel: "Gespeicherte Reise", savedPh: "Gespeicherte Reise wählen…",
    start: "Start", stopsHint: "Trag deine Halte der Reihe nach ein. Der letzte ist dein Ziel.", finalStop: "Letzter Halt", startLbl: "Von",
    date: "Tag", departAfter: "Abfahrt ab", today: "Heute", tomorrow: "Morgen", saturday: "Samstag", sunday: "Sonntag",
    stopsLegend: "Halte", addStop: "Halt hinzufügen",
    back: "Reise ändern", nothingYet: "Noch kein Ergebnis. Plane zuerst eine Reise.", storageBlocked: "Dein Browser blockiert den Speicher, darum kann das Ergebnis nicht auf einer eigenen Seite gezeigt werden.",
    optimizeHint: "Probiert Reihenfolgen deiner Halte aus und nimmt die, mit der du am frühesten zurück bist.",
    costsHint: "Zeigt, wie viel später du wegen jedes Halts zu Hause bist.",
    stayOptsHint: "Zeigt, welche früheren oder späteren Züge du nehmen könntest und wie lange du dann bleibst.",
    options: "Mehr Optionen", minTransfer: "Zeit zum Umsteigen (Min.)", maxTransfers: "Höchstens so oft umsteigen",
    optimize: "Bessere Reihenfolge für meine Halte suchen", costs: "Zeigen, wie viel Zeit jeder Halt kostet",
    stayOpts: "Andere Aufenthaltszeiten pro Halt zeigen", moreReq: "(dauert etwas länger)", plan: "Reise finden",
    busy: "Suche Verbindungen…", saveAs: "Diese Reise speichern als", saveBtn: "Speichern",
    saveNeedName: "Gib deiner Reise zuerst einen Namen.", saved: "Gespeichert als {file}",
    saveExists: "Du hast schon eine Reise namens «{name}». Ersetzen?", replace: "Ersetzen", cancel: "Abbrechen",
    ph1: "z. B. Bern", ph2: "z. B. Zürich HB", stopN: "Halt {n}", up: "Hoch", down: "Runter", remove: "Entfernen",
    moveUp: "Nach oben", moveDown: "Nach unten",
    stopPlace: "Wo", stay: "Aufenthalt (Min.)", walk: "Gehzeit dorthin (Min., einfach)", fixed: "Dort sein bis",
    result: "Deine Reise", warnings: "Bitte prüfen", dlIcs: "In den Kalender", dlJson: "Daten herunterladen",
    leg: "Fahrt {n}: {a} → {b}", changesNone: "ohne Umsteigen", changesN: "{n} Mal umsteigen", to: "nach", platform: "Gleis",
    changeAt: "Umsteigen in {stop}: {min} Min.", tight: "(knapp)", late: "+{m} Min. verspätet", early: "{m} Min. früher",
    stayAt: "Zeit in {p}: ", stayDetail: "{total}, {usable} bleiben nach dem Gehen, du wolltest {asked} Min.",
    total: "{total} insgesamt, davon {stay} an deinen Halten, {tr}", incomplete: " – nicht fertig", day1: " (+1 Tag)",
    alts: "Andere Möglichkeiten", altN: "Möglichkeit {n}: ",
    costsH: "Was dich jeder Halt kostet", noBetter: "{p}: Weglassen würde nichts bringen",
    costLater: "{p}: du bist {m} Min. später da", costEarlier: "{p}: du musst {m} Min. früher los",
    stayOptsH: "Andere Aufenthaltszeiten", planned: "(dein Plan)", noFurther: "Keine weiteren Verbindungen gefunden",
    arrives: "Ankunft", minAtStop: "{n} Min. am Halt", plain: "Reiner Text", requests: "{n} Fahrplanabfrage(n) verwendet",
    footer: "Läuft auf deinem eigenen Server. Der Fahrplan-Schlüssel bleibt auf dem Server.",
    fillIn: "Es fehlt noch: {list}.", fStart: "dein Startort", fEnd: "mindestens ein Halt (der letzte ist dein Ziel)", fDate: "der Tag (z. B. 14.11.2026)", fFixed: "eine «Dort sein bis»-Zeit wie 14:30",
    fTime: "eine Startzeit wie 08:30", unreachable: "Der Reiseplaner antwortet nicht. Prüfe den Server.",
    wrong: "Etwas ist schiefgelaufen. Versuch es nochmals.", notOk: "Nicht in Ordnung, andere Möglichkeit zeigen", noWalkAlt: "Keine andere Möglichkeit gibt dir genug Gehzeit.", h: "Std.", min: "Min.",
    todayH: "Heutige Reise", leaveIn: "Los in", nextRide: "Nächste Fahrt in", leavesAt: "Abfahrt um", onTheWay: "Unterwegs",
    arriveAt: "Ankunft in {p} um {t}", rideFrom: "{line} ab {from} um {t}", openPlan: "Plan öffnen",
    boardH: "Nächste Abfahrten", boardEmpty: "Speichere eine Reise, dann erscheinen hier ihre nächsten Abfahrten.",
    boardUpdated: "aktualisiert {t}", boardErr: "Der Fahrplan antwortet nicht. Lade in einer Minute neu.", boardErrShort: "Keine Verbindung", leadEmpty: "Plane unten eine Reise und speichere sie. Ihre nächste Abfahrt steht dann hier.",
    then: "dann {t}", onTime: "Pünktlich", lateShort: "+{m} Min.", disruption: "Störung", noDeps: "Keine Abfahrten gefunden",
    statusLoading: "Lade Abfahrten…", statusNoTrips: "Noch keine gespeicherten Reisen",
    statusDelays: "{n} verspätet", statusNoDelays: "Keine Verspätungen gemeldet", plat: "Gl. {p}",
    leadNext: "Nächste Abfahrt", leadNextLine: "{line} ab {from} nach {to}", keysHint: "Pfeiltasten wählen, Enter lädt die Reise.",
    loadTrip: "{name} ins Formular laden", liveStrip: "live",
  },
};

let LANG = "en";

function t(key, vars) {
  let s = (STRINGS[LANG] && STRINGS[LANG][key]) ?? STRINGS.en[key] ?? key;
  for (const [k, v] of Object.entries(vars || {})) s = s.split("{" + k + "}").join(String(v));
  return s;
}

function initialLang() {
  try {
    const saved = localStorage.getItem("lang");
    if (saved === "en" || saved === "de") return saved;
  } catch { /* storage blocked: fine */ }
  return (navigator.language || "en").toLowerCase().startsWith("de") ? "de" : "en";
}

function applyI18n(root) {
  root.querySelectorAll("[data-i18n]").forEach((e) => {
    e.textContent = t(e.dataset.i18n, e.dataset.n ? { n: e.dataset.n } : {});
  });
  root.querySelectorAll("[data-i18n-ph]").forEach((e) => { e.placeholder = t(e.dataset.i18nPh); });
  root.querySelectorAll("[data-i18n-label]").forEach((e) => { e.setAttribute("aria-label", t(e.dataset.i18nLabel)); e.title = t(e.dataset.i18nLabel); });
  document.title = t(document.body.dataset.titleKey || "title");
}

function setLang(lang) {
  LANG = lang;
  try { localStorage.setItem("lang", lang); } catch { /* ignore */ }
  document.documentElement.lang = lang;
  document.querySelectorAll("[data-lang]").forEach((b) => b.setAttribute("aria-pressed", String(b.dataset.lang === lang)));
  applyI18n(document);
}
