use crate::{R, V, py, service::Source, planner::*, time::*, network::encode};

pub(crate) fn motis_plan(v: &V, n: usize, back: bool) -> R<Vec<Trip>> {
    if !v.dict() { return Err(m!("bad_json_motis")) }
    let mut out = vec![];
    for it in v.at("itineraries").arr() {
        let mut t = Trip::default();
        let mut rides = vec![];
        for l in it.at("legs").arr() {
            if matches!(l.s("mode").as_str(),
                "WALK" | "BIKE" | "RENTAL" | "CAR" | "HGV" | "CAR_PARKING" | "CAR_DROPOFF" | "FLEX" |
                "DEBUG_BUS_ROUTE" | "DEBUG_RAILWAY_ROUTE" | "DEBUG_FERRY_ROUTE") {
                t.walks.push((rides.len(),
                    l.at("duration").float().unwrap_or_default() / 60.));
                continue
            }
            rides.push(l);
        }
        if rides.is_empty() || rides.iter().any(|l| l.at("cancelled").yes()) {
            continue
        }
        t.walks.retain(|(i, _)| *i == 0 || *i == rides.len());
        for l in &rides {
            let call = |k: &str, x: &str, y: &str| -> Call {
                let p = l.at(k);
                Call {
                    name: p.s("name"),
                    platform: p.first(&["track", "scheduledTrack"]),
                    time: parse_time(&l.s(x)),
                    planned: parse_time(&l.s(y)),
                }
            };
            let a = call("from", "startTime", "scheduledStartTime");
            let b = call("to", "endTime", "scheduledEndTime");
            t.rides.push(Ride {
                a,
                b,
                line: l.first(&["displayName", "routeShortName",
                    "tripShortName", "routeLongName"]),
                dir: if l.at("headsign").yes() {
                    l.s("headsign")
                } else { l.at("tripTo").s("name") },
            })
        }
        if t.rides[0].a.time.is_none() || t.rides.last().unwrap().b.time.is_none() { continue }
        for key in ["", "from", "to"] {
            for l in &rides {
                let holder = if key.is_empty() { l } else { l.at(key) };
                for a in holder.at("alerts").arr() {
                    let text = a.first(&["headerText",
                        "descriptionText"]).trim().to_string();
                    if !text.is_empty() && !t.notices.contains(&text) {
                        t.notices.push(text)
                    }
                }
            }
        }
        out.push(t)
    }
    out.sort_by_key(|t| if back { -t.end() } else { t.start() });
    out.truncate(n);
    Ok(out)
}

impl Source {
    pub(crate) fn m_lookup(&mut self, q: &str, n: i64, stops: bool) -> R<Vec<(Place, f64)>> {
        let v = self.get(&format!("/api/v1/geocode?text={}&numResults={n}{}", encode(q), if
            stops { "&type=STOP" } else { "" }))?;
        if !matches!(v, V::List(_)) { return Err(m!("bad_json_motis")) }
        let score = |x: &V| x.at("score").float().unwrap_or_default();
        let top = v.arr().iter().map(score).reduce(f64::max).filter(|x| *x != 0.).unwrap_or(1.);
        Ok(v.arr().iter().filter(|x| x.at("name").yes()).map(|x| (Place {
            name: x.s("name"),
            id: if x.s("type") == "STOP" {
                x.first(&["id"])
            } else { String::new() },
            lat: x.at("lat").float(),
            lon: x.at("lon").float(),
            source: "motis".into(),
        }, py::round_n(score(x) / top, 3))).collect())
    }

    pub(crate) fn location(&mut self, p: &Place) -> R<String> {
        if !p.id.is_empty() && (p.source == "motis" ||
            p.source.is_empty() && self.provider != "auto") {
            return Ok(p.id.clone())
        }
        if let (Some(a), Some(b)) = (p.lat, p.lon) {
            return Ok(format!("{},{}", py::float_repr(a), py::float_repr(b)))
        }
        if self.provider == "auto" && p.source != "motis" {
            let found = self.m_lookup(&p.name, 1, true)?;
            return self.location(&found.first().ok_or_else(||
                m!("motis_unknown", name = p.name))?.0)
        }
        Err(m!("no_coords", name = p.name))
    }

    pub(crate) fn m_trips(&mut self, a: &Place, b: &Place, t: i64, back: bool, n: usize,
        max: Option<i64>) -> R<Vec<Trip>> {
        let query = format!(
            "/api/v6/plan?fromPlace={}&toPlace={}&time={}&arriveBy={back}&numItineraries={n}\
             &detailedLegs=false&detailedTransfers=false{}",
            encode(&self.location(a)?),
            encode(&self.location(b)?),
            encode(&utc(t)),
            max.map(|x| format!("&maxTransfers={x}")).unwrap_or_default(),
        );
        motis_plan(&self.get(&query)?, n, back)
    }
}
