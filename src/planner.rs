use crate::{Msg, R, V, list};
use crate::{service::Source, spec::{Spec, Stop}, time::*};
use std::collections::HashMap;

#[derive(Default, Clone, Debug)]
pub(crate) struct Place {
    pub(crate) name: String,
    pub(crate) id: String,
    pub(crate) lat: Option<f64>,
    pub(crate) lon: Option<f64>,
    pub(crate) source: String,
}

#[derive(Default, Clone, Debug)]
pub(crate) struct Call {
    pub(crate) name: String,
    pub(crate) platform: String,
    pub(crate) time: Option<i64>,
    pub(crate) planned: Option<i64>,
}

impl Call {
    pub(crate) fn delay(&self) -> i64 {
        self.time.zip(self.planned).map_or(0, |(actual, planned)| round(actual - planned))
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Ride {
    pub(crate) a: Call,
    pub(crate) b: Call,
    pub(crate) line: String,
    pub(crate) dir: String,
}

#[derive(Clone, Default, Debug)]
pub(crate) struct Trip {
    pub(crate) start_time: Option<i64>,
    pub(crate) end_time: Option<i64>,
    pub(crate) rides: Vec<Ride>,
    pub(crate) walks: Vec<(usize, f64)>,
    pub(crate) notices: Vec<String>,
}

impl Trip {
    pub(crate) fn start(&self) -> i64 { self.rides[0].a.time.or(self.start_time).unwrap() }
    pub(crate) fn end(&self) -> i64 { self.rides.last().unwrap().b.time.or(self.end_time).unwrap() }
    pub(crate) fn transfers(&self) -> usize { self.rides.len() - 1 }
    pub(crate) fn gaps(&self) -> impl Iterator<Item = Option<(&str, i64)>> {
        self.rides.windows(2).map(|r| Some((r[0].b.name.as_str(), r[1].a.time? - r[0].b.time?)))
    }
}

pub(crate) struct Departure {
    pub(crate) ride: Ride,
    pub(crate) cancelled: bool,
}

#[derive(Clone)]
pub(crate) struct Plan {
    pub(crate) s: Spec,
    pub(crate) w: Vec<Place>,
    pub(crate) trips: Vec<Trip>,
    pub(crate) alt: Vec<Vec<Trip>>,
    pub(crate) warnings: Vec<Msg>,
    pub(crate) complete: bool,
}

pub(crate) struct Visit<'a> {
    pub(crate) place: &'a str,
    pub(crate) stop: &'a Stop,
    pub(crate) a: i64,
    pub(crate) b: i64,
}

impl Visit<'_> {
    pub(crate) fn usable(&self) -> i64 { round(self.b - self.a - 120 * self.stop.walk) }
}

pub(crate) fn transfers(t: &[Trip]) -> usize { t.iter().map(Trip::transfers).sum() }

impl Plan {
    pub(crate) fn start(&self) -> i64 { self.trips.first().map_or(0, Trip::start) }
    pub(crate) fn end(&self) -> i64 { self.trips.last().map_or(0, Trip::end) }
    pub(crate) fn visits(&self) -> impl Iterator<Item = Visit<'_>> {
        self.trips.windows(2).enumerate().map(|(i, p)| Visit {
            place: &self.w[i + 1].name,
            stop: &self.s.stops[i],
            a: p[0].end(),
            b: p[1].start(),
        })
    }

    pub(crate) fn stay(&self) -> i64 { self.visits().map(|v| v.b - v.a).sum() }
    pub(crate) fn validate(&self) -> Vec<Msg> {
        let mut out = vec![];
        if self.trips.is_empty() { return out }
        for v in self.visits() {
            let s = v.stop;
            let got = v.usable();
            if s.walk != 0 && v.b - v.a < 120 * s.walk {
                out.push(m!("walk_short", place = v.place, wanted = s.walk, got = (v.b-v.a).div_euclid(120)))
            } else if got < s.stay || got >= s.stay + 15 {
                out.push(m!(if
                    got<s.stay { "stay_short" } else { "stay_long" }, place = v.place, asked = s.stay, got = got))
            }
        }
        for (s, t) in self.s.stops.iter().zip(&self.trips) {
            if let Some(f) = &s.fixed && t.end() > self.s.dt(f) {
                out.push(m!("fixed_missed", place = s.name, arr = hm(t.end()), fixed = f))
            }
        }
        if let Some(x) = &self.s.arr && self.end() > self.s.dt(x) {
            out.push(m!("deadline_missed", arr = hm(self.end()), deadline = x))
        }
        if let Some(x) = &self.s.dep && self.start() < self.s.dt(x) {
            out.push(m!("start_early", dep = hm(self.start()), after = x))
        }
        for t in &self.trips {
            for (stop, g) in t.gaps().flatten() {
                if g < 0 || g < self.s.min * 60 {
                    out.push(m!(if
                        g < 0 { "transfer_impossible" } else { "transfer_tight" }, stop = stop,
                            min = format!("{:.0}", g
                    as f64/60.), wanted = self.s.min))
                }
            }
            for r in &t.rides {
                if r.a.delay() >= 3 {
                    out.push(m!("late", line = r.line, stop = r.a.name, min = r.a.delay()))
                }
            }
        }
        if day(self.start()) != day(self.end()) {
            out.push(m!("after_midnight"))
        }
        let mut seen = std::collections::HashSet::new();
        for text in self.trips.iter().flat_map(|t| &t.notices) {
            if seen.insert(text) { out.push(m!("disruption", text = text)) }
        }
        out
    }
}

impl Source {
    fn forward(
        &mut self,
        s: &Spec,
        w: &[Place],
        i: usize,
        previous: Option<&Trip>,
        fixed: Option<i64>,
    ) -> R<(i64, Option<i64>, Vec<Trip>)> {
        let when = match previous {
            None => s.dt(s.dep.as_deref().unwrap_or("00:00")),
            Some(t) => t.end() + s.stops[i - 1].gap(),
        };
        let mut trips = self.trips(&w[i], &w[i + 1], when, false, 4, s.max)?;
        if let Some(f) = fixed {
            trips.extend(self.trips(&w[i], &w[i + 1], f, true, 4, s.max)?);
        }
        let limit = if i == s.stops.len() { s.arr.as_ref().map(|a| s.dt(a)) } else { fixed };
        Ok((when, limit, trips))
    }

    fn backward(
        &mut self,
        s: &Spec,
        w: &[Place],
        i: usize,
        following: Option<&Trip>,
        fixed: Option<i64>,
    ) -> R<(i64, Option<i64>, Vec<Trip>)> {
        let when = match following {
            None => s.dt(s.arr.as_deref().unwrap()),
            Some(t) => t.start() - s.stops[i].gap(),
        };
        let target = fixed.unwrap_or(when).min(when);
        let trips = self.trips(&w[i], &w[i + 1], target, true, 4, s.max)?;
        Ok((when, Some(target), trips))
    }
    // Chains always grow at the tail. For arrive-by searches that means
    // chronological order is restored only after ranking and deduplication.
    fn plan(&mut self, s: &Spec, w: &[Place]) -> R<Plan> {
        let back = s.back();
        let mut p = Plan {
            s: s.clone(),
            w: w.into(),
            trips: vec![],
            alt: vec![],
            warnings: vec![],
            complete: true,
        };
        let mut chains = vec![(Vec::<Trip>::new(), 0)];
        let n = s.stops.len();
        for step in 0..=n {
            let i = if back { n - step } else { step };
            let fixed = s.stops.get(i).and_then(|x| x.fixed.as_ref()).map(|f| s.dt(f));
            let mut next = vec![];
            for (chain, bad) in &chains {
                let (when, limit, got) = if back {
                    self.backward(s, w, i, chain.last(), fixed)?
                } else {
                    self.forward(s, w, i, chain.last(), fixed)?
                };
                for t in got {
                    if !back && t.start() < when { continue }
                    let score = bad + i32::from(limit.is_some_and(|l| t.end() > l));
                    let mut c = chain.clone();
                    c.push(t);
                    next.push((c, score))
                }
            }
            if next.is_empty() {
                p.complete = false;
                p.warnings.push(m!("no_connection", a = w[i].name, b = w[i+1].name));
                if !back {
                    p.trips = chains.remove(0).0;
                    if !p.trips.is_empty() {
                        let tomorrow = day(parse_time(&day(p.end())).unwrap() + 36 * 3600);
                        let at =
                            parse_time(&format!("{tomorrow}T04:00:{:02}", local(p.end()).second())).unwrap();
                        if let Ok(ts) = self.trips(&w[i], &w[i + 1], at, false, 1, s.max) &&
                            let Some(t) = ts.first() {
                            p.warnings.push(m!("nearest_alt", time = hm(t.start())))
                        }
                    }
                }
                self.deadline.left()?;
                p.warnings.extend(p.validate());
                return Ok(p)
            }
            // Stable sort matters when two chains share a final train.
            next.sort_by_key(|(c, b)| {
                let t = c.last().unwrap();
                (*b, if back { -t.start() } else { t.end() }, transfers(c))
            });
            let mut seen = std::collections::HashSet::new();
            chains = next.into_iter().filter(|(c, _)| {
                let t = c.last().unwrap();
                seen.insert((t.start(), t.end(),
                    t.rides.iter().map(|r| r.line.clone()).collect::<Vec<_>>()))
            }).take(3).collect()
        }
        for (mut c, _) in chains {
            if back { c.reverse() }
            if p.trips.is_empty() { p.trips = c } else { p.alt.push(c) }
        }
        p.warnings = p.validate();
        Ok(p)
    }

    pub(crate) fn resolve_plan(&mut self, s: &Spec) -> R<Plan> {
        let mut w = vec![self.resolve(&s.a)?];
        for st in &s.stops { w.push(self.resolve(&st.name)?) }
        w.push(self.resolve(&s.b)?);
        let free: Vec<_> = s.stops.iter().enumerate().filter_map(|(i, x)|
            x.fixed.is_none().then_some(i)).collect();
        if !s.opt || free.len() < 2 { return self.plan(s, &w) }
        if free.len() > 6 {
            return Err(m!("too_many_free", n = free.len(), limit = 6))
        }
        let start = s.dt(s.dep.as_ref().or(s.arr.as_ref()).map_or("00:00",
            String::as_str));
        let mut cache = HashMap::new();
        let mut scores = vec![];
        // Lexicographic permutations match itertools, including tie breaks.
        let mut order = free.clone();
        let build = |order: &[usize]| {
            let (mut ns, mut nw) = (s.clone(), w.clone());
            for (&i, &j) in free.iter().zip(order) {
                ns.stops[i] = s.stops[j].clone();
                nw[i + 1] = w[j + 1].clone()
            }
            (ns, nw)
        };
        loop {
            let (_, nw) = build(&order);
            let mut cost = Some(0i64);
            for ab in nw.windows(2) {
                let d = cache.entry((ab[0].name.clone(),
                    ab[1].name.clone())).or_insert_with(|| self.trips(&ab[0], &ab[1], start, false, 1,
                    None).ok()?.first().map(|t| t.end() - t.start()));
                self.deadline.left()?;
                cost = cost.zip(*d).map(|(a, b)| a + b)
            }
            if let Some(c) = cost { scores.push((c, order.clone())) }
            let Some(i) = order.windows(2).rposition(|x| x[0] < x[1]) else { break };
            let j = order.iter().rposition(|&k| k > order[i]).unwrap();
            order.swap(i, j);
            order[i + 1..].reverse();
        }
        scores.sort_by_key(|e| e.0);
        let mut plans = vec![];
        for (_, o) in scores.iter().take(2) {
            let (ns, nw) = build(o);
            plans.push(self.plan(&ns, &nw)?)
        }
        plans.into_iter().min_by_key(|p| (!p.complete,
            p.trips.last().map_or(i64::MAX,
            Trip::end))).map_or_else(|| self.plan(s, &w), Ok)
    }

    pub(crate) fn costs(&mut self, p: &Plan) -> R<V> {
        let mut out = vec![];
        for (i, st) in p.s.stops.iter().enumerate() {
            let mut s = p.s.clone();
            let mut w = p.w.clone();
            s.stops.remove(i);
            w.remove(i + 1);
            let other = self.plan(&s, &w)?;
            let back = s.back();
            out.push(obj! {
                "place": &st.name,
                "minutes": other.complete.then(|| round(if
                    back { other.start()-p.start() } else { p.end()-other.end() })),
                "kind": if back { "earlier start" } else { "later arrival" }
            })
        }
        Ok(list(out))
    }

    pub(crate) fn options(&mut self, p: &Plan) -> R<V> {
        let mut out = vec![];
        for (i, v) in p.visits().enumerate() {
            let chosen = &p.trips[i + 1];
            let ts = self.trips(&p.w[i + 1], &p.w[i + 2], v.a + v.stop.gap(),
                false, 5, p.s.max)?;
            out.push(obj! {
                "place": v.place,
                "options": list(ts.iter().map(|t| obj! {
                    "dep": iso(t.start()),
                    "arr": iso(t.end()),
                    "line": &t.rides[0].line,
                    "stay_min": round(t.start()-v.a-120*v.stop.walk),
                    "chosen": t.start() == chosen.start() && t.end() == chosen.end() }))
            })
        }
        Ok(list(out))
    }
}
