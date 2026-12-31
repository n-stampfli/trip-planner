use super::*;
use crate::time::{live_stamp, parse_time, iso, round};
use crate::planner::Trip;

fn merge(v: &mut V, other: &V) {
    if let V::Dict(entries) = other {
        for (k, x) in entries {
            v.set(&py::to_string(k).unwrap_or_default(), x.clone())
        }
    }
}

fn routes() -> Vec<V> {
    let mut names = trip_files();
    names.sort_by_cached_key(|n| std::cmp::Reverse(fs::metadata(format!("trips/{n}")).and_then(|m|
        m.modified()).ok()));
    names.into_iter().map(|n| {
        let mut v = obj! {
            "name": &n,
            "label": n.rsplit_once('.').unwrap().0 };
        if let Ok(s) = Spec::load(&format!("trips/{n}")) {
            v.set("from", s.a);
            v.set("to", s.stops.first().map_or(&s.b, |x| &x.name));
            v.set("via", s.stops.len());
            v.set("end", s.b)
        } else { v.set("error", "unreadable") }
        v
    }).collect()
}

fn departure(t: &Trip) -> V {
    let r = &t.rides[0];
    obj! {
        "line": &r.line,
        "direction": &r.dir,
        "from": &r.a.name,
        "to": &r.b.name,
        "dep": r.a.time.map(iso),
        "dep_planned": r.a.planned.or(r.a.time).map(iso),
        "arr": r.b.time.map(iso),
        "platform": &r.a.platform,
        "delay_min": r.a.delay(),
        "start": iso(t.start()),
        "end": iso(t.end()),
        "transfers": t.transfers(),
        "minutes": round(t.end()-t.start())
    }
}

fn offline() -> V {
    obj! {
        "caption": "Timetable not answering",
        "pill": "Offline" }
}

pub(super) struct Entry {
    at: Instant,
    ttl: Duration,
    value: V,
    timed_out: bool,
}

impl Entry {
    fn fresh(&self) -> bool { self.at.elapsed() < self.ttl }
}

fn dep_key(a: &str, b: &str) -> String { format!("dep{a:?}{b:?}") }

enum Query {
    Ride,
    Departures(u32),
}

impl Query {
    fn deadline(&self, shared: Deadline) -> (Deadline, bool) {
        let start = Instant::now();
        let left = shared.end.saturating_duration_since(start);
        // Give a 25-second answer time to arrive and be parsed. Even two
        // stalls leave room for a fast third row on an otherwise empty board.
        let allowance = match self {
            Self::Ride => Deadline::duration(15),
            Self::Departures(rows) => (left / *rows).max(Deadline::duration(27)),
        };
        (Deadline { end: start + left.min(allowance) }, left < allowance)
    }

    fn finish(&self, result: R<V>) -> V {
        if matches!(self, Self::Ride) { return result.unwrap_or_else(|_| obj! {}) }
        let mut row = result.unwrap_or_else(|err| obj! {
            "departures": list([]),
            "notices": list([]),
            "error": &err.en,
            "error_i18n": err.languages()
        });
        row.set("updated", live_stamp());
        row
    }
}

// Today's optional ride refresh and all rows share both budgets.
struct Refresh {
    deadline: Deadline,
    queue_left: std::cell::Cell<Duration>,
    busy: std::cell::Cell<bool>,
}

impl Refresh {
    fn new(deadline: Deadline) -> Self {
        Self {
            deadline,
            queue_left: std::cell::Cell::new(Deadline::duration(10)),
            busy: std::cell::Cell::new(false),
        }
    }

    fn enter<'a>(&self, app: &'a App) -> R<sync::Turn<'a>> {
        let start = Instant::now();
        let turn = app.queue.enter(self.deadline, self.queue_left.get());
        self.queue_left.set(self.queue_left.get().saturating_sub(start.elapsed()));
        if turn.as_ref().is_err_and(|e| e.code == "provider_busy") { self.busy.set(true); }
        turn
    }
}

impl App {
    pub(super) fn live(&self, deadline: Deadline) -> R<V> {
        let stamp = live_stamp();
        let refresh = Refresh::new(deadline);
        let today = self.today(Some(&refresh));
        let trips = self.board(&refresh);
        Ok(obj! {
            "now": stamp,
            "today": today,
            "trips": trips })
    }

    fn cached(&self, refresh: &Refresh, key: String, query: Query, f: impl FnOnce(&mut Source) -> R<V>) -> V {
        let hit = || lock(&self.cache).get(&key).filter(|e| e.fresh()).map(|e| e.value.clone());
        if let Some(v) = hit() { return v }
        let turn = match refresh.enter(self) {
            Ok(turn) => turn,
            Err(e) => {
                // Queue contention says nothing about the timetable. Keep the
                // original timestamp and never store a synthetic failure.
                if e.code == "provider_busy" && matches!(query, Query::Departures(_))
                    && let Some(old) = lock(&self.cache).get(&key)
                    && !old.value.at("error").yes() {
                    let mut row = old.value.clone();
                    row.set("age_seconds", old.at.elapsed().as_secs() as i64);
                    return row
                }
                return query.finish(Err(e))
            }
        };
        // A refresh ahead of us may already have populated this key.
        if let Some(v) = hit() { return v }
        // Only the board clock runs while waiting for the provider.
        let (deadline, shortened) = query.deadline(refresh.deadline);
        if let Err(e) = deadline.left() { return query.finish(Err(e)) }
        let mut attempted = false;
        let result = self.with_source(turn, deadline, |src| {
            let before = src.count;
            let result = f(src);
            attempted = src.count != before;
            result
        });
        let timed_out = result.as_ref().is_err_and(|e| e.code == "request_timeout");
        let value = query.finish(result);
        if timed_out && (shortened || !attempted) { return value }
        let seconds = match query {
            _ if timed_out || value.at("error").yes() => 30,
            Query::Ride => 60,
            Query::Departures(_) => 120,
        };
        let entry = Entry { at: Instant::now(), ttl: Deadline::duration(seconds), value: value.clone(), timed_out };
        let mut cache = lock(&self.cache);
        cache.insert(key, entry);
        if cache.len() > 64 {
            let mut keys: Vec<_> = cache.iter().map(|(k, x)| (x.at, k.clone())).collect();
            keys.sort();
            for (_, k) in keys.into_iter().take(16) { cache.remove(&k); }
        }
        value
    }

    fn deps(&self, refresh: &Refresh, a: &str, b: &str, remaining: u32) -> V {
        self.cached(refresh, dep_key(a, b), Query::Departures(remaining), |s| {
            let time = now();
            let from = s.resolve(a)?;
            let to = s.resolve(b)?;
            let trips = s.trips(&from, &to, time, false, 3, None)?;
            let mut seen = std::collections::HashSet::new();
            Ok(obj! {
                "departures": list(trips.iter().map(departure)),
                "notices": list(trips.iter().flat_map(|t| &t.notices).filter(|x| seen.insert(*x)).map(val)),
                "error": V::Null
            })
        })
    }

    fn board(&self, refresh: &Refresh) -> V {
        let mut rows: Vec<_> = routes().into_iter().take(6).collect();
        let mut pending = Vec::new();
        {
            let cache = lock(&self.cache);
            for (i, row) in rows.iter_mut().enumerate() {
                if row.at("error").yes() { continue }
                let entry = cache.get(&dep_key(&row.s("from"), &row.s("to")));
                if let Some(hit) = entry.filter(|e| e.fresh()) {
                    merge(row, &hit.value);
                } else {
                    pending.push((entry.is_some_and(|e| e.timed_out), entry.map(|e| e.at), i));
                }
            }
        }
        // Missing rows first, then the oldest expired results, then full
        // timeouts. A shortened attempt never moves a row back in this order.
        pending.sort_unstable();
        for (n, &(_, _, i)) in pending.iter().enumerate() {
            let row = &mut rows[i];
            let d = self.deps(refresh, &row.s("from"), &row.s("to"), (pending.len() - n) as u32);
            merge(row, &d);
        }
        list(rows)
    }

    fn today(&self, refresh: Option<&Refresh>) -> V {
        let last = lock(&self.last).clone();
        let result = last.at("result");
        let p = result.at("plan");
        let time = now();
        let (Some(a), Some(b)) = (parse_time(&p.s("start")),
            parse_time(&p.s("end"))) else { return V::Null };
        if b <= time || a > time && day(a) != day(time) { return V::Null }
        let mut info = obj! {
            "start": p.s("start"),
            "end": p.s("end"),
            "waypoints": p.at("waypoints").clone(),
            "result_id": result.at("id").clone(),
            "ride": V::Null
        };
        for (i, l) in p.at("legs").arr().iter().enumerate() {
            let rides = l.at("rides").arr();
            for (k, r) in rides.iter().enumerate() {
                if parse_time(&r.s("dep")).is_none_or(|d| d < time - 60) {
                    continue
                }
                info.set("state",
                    if i == 0 && k == 0 { "before" } else { "on_trip" });
                info.set("leg", i);
                let mut ride = r.clone();
                ride.set("platform", r.s("dep_platform"));
                ride.set("delay_min", r.at("dep_delay_min").clone());
                ride.set("live", false);
                ride.set("notices", list([]));
                let Some(refresh) = refresh else {
                    info.set("ride", ride);
                    return info
                };
                let key = format!("ride{i}:{}:{}", r.s("dep_planned"), r.s("line"));
                let live = self.cached(refresh, key, Query::Ride, |s| {
                    let w = last.at("wps").arr();
                    let first = &rides[0];
                    let stamp = first.first(&["dep_planned", "dep"]);
                    if w.len() > i + 1 && let Some(t) = parse_time(&stamp) {
                        let trips = s.trips(&Place::from(&w[i]), &Place::from(&w[i + 1]), t - 120, false, 4, None)?;
                        for tr in trips {
                            let x = &tr.rides[0];
                            if x.line != first.s("line") ||
                                x.a.planned.or(x.a.time).map(iso).as_deref() != Some(&stamp) {
                                continue
                            }
                            if let Some(y) = tr.rides.iter().find(|x|
                                x.line == r.s("line") && x.a.name == r.s("from")) {
                                let platform = if y.a.platform.is_empty() {
                                    r.s("dep_platform")
                                } else { y.a.platform.clone() };
                                return Ok(obj! {
                                    "dep": y.a.time.map(iso),
                                    "platform": platform,
                                    "delay_min": y.a.delay(),
                                    "live": true,
                                    "notices": list(tr.notices.iter().map(val))
                                })
                            }
                            break
                        }
                    }
                    Ok(obj! {})
                });
                merge(&mut ride, &live);
                info.set("ride", ride);
                return info
            }
        }
        info.set("state", "riding");
        info
    }

    fn summary(&self, refresh: Option<&Refresh>) -> V {
        let today = self.today(refresh);
        let ride = today.at("ride");
        let caption = |r: &V| {
            let mut line = r.s("line");
            if line.is_empty() { line = "Ride".into() }
            if r.at("platform").yes() {
                line += &format!(", platform {}", r.s("platform"))
            }
            line
        };
        let pill = |r: &V, v: &V| {
            let delay = r.at("delay_min").num().unwrap_or(0);
            if delay > 0 {
                format!("+{delay} min")
            } else if v.at("notices").yes() {
                "Disruption".into()
            } else { "On time".into() }
        };
        if ride.yes() && let Some(dep) = parse_time(&ride.s("dep")) {
            let mins = round(dep - now()).max(0);
            let when = if mins < 90 {
                format!("in {mins} min")
            } else { "today".into() };
            return obj! {
                "value": hm(dep),
                "unit": if today.s("state") == "before"{ "leave" } else { "next ride" },
                "caption": format!("{when} · {}", caption(ride)),
                "pill": pill(ride, ride)
            }
        }
        if today.s("state") == "riding" {
            return obj! {
                "value": hm(parse_time(&today.s("end")).unwrap()),
                "unit": "arrive",
                "caption": "Today's trip, last ride",
                "pill": "On the way"
            }
        }
        let Some(refresh) = refresh else {
            return obj! {
                "unit": "next departure",
                "caption": "Updating" }
        };
        let recent = {
            let last = lock(&self.last);
            let w = last.at("wps").arr();
            (w.len() > 1).then(|| (w[0].s("name"), w[1].s("name")))
        };
        let Some((a, b)) = recent.or_else(|| routes().into_iter().find(|v|
            !v.at("error").yes()).map(|v| (v.s("from"),
            v.s("to")))) else {
            return obj! {
                "caption": "No saved trips yet" }
        };
        let d = self.deps(refresh, &a, &b, 1);
        if d.at("error").yes() { return offline() }
        let rides = d.at("departures").arr();
        let Some(x) = rides.first() else {
            return obj! {
                "caption": "No departures found" }
        };
        let mut text = caption(x);
        if rides.len() > 1 {
            text += &format!(", then {}", rides[1].s("dep").get(11..16).unwrap_or(""))
        }
        obj! {
            "value": x.s("dep").get(11..16).unwrap_or(""),
            "unit": "next departure",
            "caption": text,
            "pill": pill(x, &d)
        }
    }

    pub(super) fn launcher(&self) -> V {
        let mut t = lock(&self.tile);
        if !t.running && t.value.as_ref().is_none_or(|x| x.0.elapsed().as_secs() >= 60) {
            let app = self.clone();
            let generation = t.generation;
            t.running = true;
            if std::thread::Builder::new().stack_size(http::THREAD_STACK).spawn(move
                || {
                let refresh = Refresh::new(Deadline::lookup(Instant::now()));
                let v = std::panic::catch_unwind(std::panic::AssertUnwindSafe(||
                    app.summary(Some(&refresh)))).unwrap_or_else(|_| offline());
                let mut t = lock(&app.tile);
                if t.generation == generation && !refresh.busy.get() {
                    t.value = Some((Instant::now(), v))
                }
                t.running = false;
                app.ready.notify_all();
            }).is_err() {
                t.running = false;
                return offline()
            }
        }
        if t.value.is_none() {
            t = self.ready.wait_timeout_while(t, Duration::from_millis(800),
                |t| t.running).unwrap_or_else(|e| e.into_inner()).0
        }
        if let Some((at, value)) = &t.value && at.elapsed() < Duration::from_secs(120) {
            return value.clone()
        }
        // A busy refresh must not replace a good tile, or hide a saved
        // itinerary. Release the tile before taking the last-plan lock.
        drop(t);
        self.summary(None)
    }
}
