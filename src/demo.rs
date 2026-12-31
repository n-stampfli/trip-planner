use crate::{planner::*, stations::*, time::*};

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter_map(|c| match c {
        'ä' | 'à' | 'á' | 'â' => Some('a'),
        'ü' | 'ù' | 'ú' | 'û' => Some('u'),
        'ö' | 'ò' | 'ó' | 'ô' => Some('o'),
        'é' | 'ë' | 'è' | 'ê' => Some('e'),
        c if c.is_ascii() => Some(c),
        _ => None,
    }).collect::<String>().trim().to_owned()
}

pub(crate) fn demo_lookup(q: &str, n: i64) -> Vec<(Place, f64)> {
    let q = norm(q);
    let mut hits: Vec<_> = STATIONS.iter().filter(|s|
        !q.is_empty() && norm(s).contains(&q)).collect();
    hits.sort_by_key(|s| (!norm(s).starts_with(&q), s.chars().count()));
    hits.into_iter().take(n as
    usize).enumerate().map(|(i, s)| (Place {
        name: (*s).into(),
        id: format!("demo:{}", norm(s)),
            ..Default::default()
    }, 1. - i as f64 * 0.1)).collect()
}

pub(crate) fn demo_trips(a: &str, b: &str, when: i64, back: bool, n: usize,
    max: Option<i64>) -> Vec<Trip> {
    if a == b { return vec![] }
    let direct_time = direct(a, b);
    let step = if direct_time.is_some() { 15 } else { 30 };
    let part = direct_time.map(|x| x *
        60).unwrap_or_else(|| 30 *
        (direct(a, "Olten").unwrap_or(45) + direct(b, "Olten").unwrap_or(45)));
    let start = parse_time(&format!("{}T05:00", day(when))).unwrap();
    let mut out = vec![];
    for i in 0..=1110 / step {
        let dep = start + i * step * 60;
        if !back && dep < when { continue }
        let late = if (300 + i * step) % 90 == 0 { 240 } else { 0 };
        let mut t = Trip::default();
        let mut ride = |x: &str, y: &str, k: i64| {
            let planned = dep + k * (part + 360);
            let delay = if k == 0 { late } else { 0 };
            let call = |name: &str, p: i64, time: i64| Call {
                name: name.into(),
                platform: p.to_string(),
                time: Some(time + delay),
                planned: Some(time),
            };
            t.rides.push(Ride {
                a: call(x, 3 + i % 9, planned),
                b: call(y, 1 + (i + k) % 12, planned + part),
                line: LINES[(i + k) as usize % LINES.len()].into(),
                dir: y.into(),
            })
        };
        if direct_time.is_some() {
            ride(a, b, 0)
        } else { ride(a, "Olten", 0); ride("Olten", b, 1) }
        if late > 0 && a == "Bern" {
            t.notices.push("Demo notice: construction work, a few minutes longer.".into())
        }
        if !back || t.end() <= when { out.push(t) }
        if !back && out.len() == n { break }
    }
    if back { out.reverse(); out.truncate(n) }
    out.retain(|t| max.is_none_or(|m| t.transfers() as i64 <= m));
    out
}
