use crate::{V, Msg, list, val, planner::*, time::*};

fn dur(s: i64) -> String {
    let m = round(s);
    if m >= 60 {
        format!("{} h {:02} min", m/60, m%60)
    } else { format!("{m} min") }
}

pub(crate) fn delay(m: i64) -> String {
    if m == 0 { String::new() } else { format!(" ({m:+})") }
}

pub(crate) fn plat(p: &str) -> String {
    if p.is_empty() { String::new() } else { format!("Gl. {p}") }
}

pub(crate) fn time_day(t: i64, date: &str) -> String {
    let days = round((parse_time(&day(t)).unwrap() - parse_time(date).unwrap()) /
        1440);
    if days > 0 { format!("+{days}d {}", hm(t)) } else { hm(t) }
}

impl Plan {
    pub(crate) fn json(&self) -> V {
        obj! {
            "complete": self.complete,
            "waypoints": list(self.w.iter().map(|p| val(&p.name))),
            "start": self.trips.first().map(|t| iso(t.start())),
            "end": self.trips.last().map(|t| iso(t.end())),
            "total_min": round(self.end()-self.start()),
            "stay_min": round(self.stay()),
            "transfers": transfers(&self.trips),
            "legs": list(self.trips.iter().enumerate().map(|(i, t)| obj! {
                "from": &self.w[i].name,
                "to": &self.w[i+1].name,
                "rides": list(t.rides.iter().map(|r| obj! {
                    "line": &r.line,
                    "direction": &r.dir,
                    "from": &r.a.name,
                    "to": &r.b.name,
                    "dep": r.a.time.map(iso),
                    "arr": r.b.time.map(iso),
                    "dep_planned": r.a.planned.map(iso),
                    "arr_planned": r.b.planned.map(iso),
                    "dep_platform": &r.a.platform,
                    "arr_platform": &r.b.platform,
                    "dep_delay_min": r.a.delay() })),
                "transfers": list(t.gaps().map(|gap| gap.map_or(V::Null, |(s, g)| obj! {
                    "stop": s,
                    "min": round(g) }))) })),
            "visits": list(self.visits().map(|v| obj! {
                "place": v.place,
                "arrive": iso(v.a),
                "leave": iso(v.b),
                "total_min": round(v.b-v.a),
                "usable_min": v.usable(),
                "asked_min": v.stop.stay })),
            "warnings": list(self.warnings.iter().map(|w| val(&w.en))),
            "warning_codes": list(self.warnings.iter().map(|w| val(&w.code))),
            "warnings_i18n": list(self.warnings.iter().map(Msg::languages))
        }
    }

    pub(crate) fn text(&self) -> String {
        let d = local(self.s.dt("00:00"));
        let h = |t| time_day(t, &self.s.date);
        let wd = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday",
        "Saturday"][d.week_day() as usize];
        let mut out =
            vec![format!("{wd} {:02}.{:02}.{:04}: {}", d.month_day(), d.month(), d.year(),
                self.w.iter().map(|p|p.name.as_str()).collect::<Vec<_>>().join(" -> "))];
        for (i, t) in self.trips.iter().enumerate() {
            out.push(format!("\nLeg {}: {} -> {}  ({}, {} transfer(s))", i+1, self.w[i].name, self.w[i+1].name,
                dur(t.end()-t.start()), t.transfers()));
            for j in 0..=t.rides.len() {
                for &(_, m) in
                t.walks.iter().filter(|(k, m)| *k == j && *m != 0.) {
                    out.push(format!("    walk {m:.0} min"))
                }
                let Some(r) = t.rides.get(j) else { break };
                if j > 0 && let Some((dep, arr)) = r.a.time.zip(t.rides[j-1].b.time) {
                    out.push(format!("    Transfer at {}: {:.0} min", t.rides[j-1].b.name, (dep-arr) as f64/60.))
                }
                let call = |x: &Call|
                    format!("{}{} {}{}", x.time.map(h).unwrap_or_default(), delay(x.delay()), x.name, if
                    x.platform.is_empty() { String::new() } else { format!("  Gl. {}", x.platform) });
                let dir = if r.dir.is_empty() {
                    String::new()
                } else { format!(" to {}", r.dir) };
                out.push(format!("  {}  -> {}{dir} ->  {}", call(&r.a), r.line, call(&r.b)))
            }
            if let Some(v) = self.visits().nth(i) {
                let walk = if v.stop.walk == 0 {
                    String::new()
                } else {
                    format!(", {} min after walking {} min", v.usable(), 2*v.stop.walk)
                };
                out.push(format!("  Stay at {}: {}-{} ({} min{walk}, you asked {})", v.place, h(v.a), h(v.b),
                    round(v.b-v.a), v.stop.stay))
            }
        }
        if !self.trips.is_empty() {
            let total = self.end() - self.start();
            out.push(format!(
                "\nSummary\n  {} -> {}, total {}\n  Time in vehicles/transfers: {}, time at stops: {}\n  \
                Transfers: {}", h(self.start()), h(self.end()), dur(total), dur(total-self.stay()),
                dur(self.stay()), transfers(&self.trips)))
        }
        if !self.warnings.is_empty() {
            out.push("\nWarnings".into());
            for w in &self.warnings { out.push(format!("  ! {}", w.en)) }
        }
        if !self.alt.is_empty() {
            out.push("\nAlternatives (same stops, different connections)".into());
            for (i, a) in self.alt.iter().enumerate() {
                out.push(format!("  {}) {} -> {}, {} transfer(s)", i+1, h(a[0].start()),
                    h(a.last().unwrap().end()), transfers(a)))
            }
        }
        out.join("\n")
    }

    pub(crate) fn ics(&self) -> String {
        let mut s =
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//trip-planner//EN\r\nCALSCALE:GREGORIAN\r\n".to_owned();
        let escape = |x: String| x.replace('\\',
            "\\\\").replace(';',
            "\\;").replace(',', "\\,").replace('\n', "\\n");
        let mut event = |uid: String, a, b, title, desc| {
            let start = utc(a).replace(['-', ':'], "");
            let end = utc(b).replace(['-', ':'], "");
            s.push_str(&format!(
                "BEGIN:VEVENT\r\nUID:{uid}@trip-planner\r\nDTSTAMP:{start}\r\nDTSTART:{start}\r\nDTEND:{end}\r\n\
                SUMMARY:{}\r\nDESCRIPTION:{}\r\nEND:VEVENT\r\n", escape(title), escape(desc)))
        };
        for (i, t) in self.trips.iter().enumerate() {
            for (j, r) in t.rides.iter().enumerate() {
                let Some((dep, arr)) = r.a.time.zip(r.b.time) else { continue };
                event(format!("ride-{i}-{j}"), dep, arr,
                    format!("{} {} -> {}", r.line, r.a.name, r.b.name),
                    format!("Direction {}. {}", r.dir, plat(&r.a.platform)).trim().into())
            }
        }
        for (k, v) in self.visits().enumerate() {
            event(format!("stay-{k}"), v.a, v.b, format!("Stop: {}", v.place),
                format!("{} min at the stop ({} min after walking)", round(v.b-v.a), v.usable()))
        }
        s + "END:VCALENDAR\r\n"
    }
}
