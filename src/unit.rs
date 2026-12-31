#[cfg(test)]
mod tests {
    use crate::network::{response, Bucket};
    use crate::time::{parse_time, hm, utc};
    use crate::ojp::duration;
    use std::time::Duration;
    use crate::spec::plain;

    #[test]
    fn limits() {
        for (b, r, s) in [(5, 40., 1.5), (3, 30., 2.)] {
            let mut x = Bucket::new(b as f64, r);
            let t = x.last;
            for _ in 0..b { assert_eq!(x.wait(t), 0.) }
            assert_eq!(x.wait(t), s);
            assert_eq!(x.wait(t+Duration::from_secs_f64(s)), 0.)
        }
    }

    #[test]
    fn protocol() {
        let a =
            response(
                &b"HTTP/1.1 429 Busy\r\nRetry-After: 9999999999999999999999999\r\nTransfer-Encoding: chunked\r\n\
                \r\n2\r\nok\r\n0\r\n\r\n"[..]).unwrap();
        assert_eq!(a.retry, Some(30));
        assert_eq!(a.data, b"ok");
        assert!(response(&b"HTTP/1.1 200 OK\r\nContent-Length: 5000000\r\n\r\n"[..]).is_err())
    }

    #[test]
    fn clock_changes() {
        let t = |s| parse_time(s).unwrap();
        assert_eq!(hm(t("2026-03-29T01:45")+1800), "03:15");
        assert_eq!(hm(t("2026-10-25T02:30")+3600), "02:30");
        assert_eq!(utc(t("2026-10-25T02:30")), "2026-10-25T00:30:00Z");
        assert_eq!(hm(t("2026-03-29T02:30")), "03:30")
    }

    #[test]
    fn scalars() {
        for (s, v) in
        [("08:00", "08:00"), ("12:30", "750"), ("0x10", "16"),
        ("017", "15"), ("no", "False"), ("ON", "True"),
        ("~", "None")] {
            assert_eq!(plain(s).string(), v)
        }
        assert_eq!(duration("P1DT1H2M30S"), Some(1502.5))
    }
}

#[cfg(test)]
mod regression {
    use crate::{read_json, service::Source, planner::Place, output::time_day};
    use crate::network::Bucket;
    use crate::time::{parse_time, hm, utc};
    use crate::ojp::{duration, ojp_trips, xml, txt, nodes};
    use crate::motis::motis_plan;
    use std::time::Duration;

    #[test]
    fn swiss_clock() {
        for (day, expected) in [("2026-11-15", "07:12"), ("2026-07-15", "06:12")] {
            let t = parse_time(&format!("{day}T08:12")).unwrap();
            assert_eq!(utc(t), format!("{day}T{expected}:00Z"));
        }
        let start = parse_time("2026-03-29T01:30").unwrap();
        assert_eq!(parse_time("2026-03-29T03:30").unwrap()-start, 3600);
        let night = parse_time("2026-11-15T23:50").unwrap();
        assert_eq!(time_day(night+1200, "2026-11-15"), "+1d 00:10");
        for (d, v) in [("PT1H5M", Some(65.)), ("PT30S", Some(0.5)), ("P1DT2H", Some(1560.)), ("bad", None)] {
            assert_eq!(duration(d), v)
        }
    }

    #[test]
    fn moving_window() {
        for (burst, rate) in [(5, 40), (3, 30)] {
            let mut bucket = Bucket::new(burst as f64, rate as f64);
            let mut t = bucket.last;
            let mut stamps = vec![];
            for _ in 0..300 {
                loop {
                    let wait = bucket.wait(t);
                    if wait == 0. { break }
                    t+=Duration::from_secs_f64(wait).max(Duration::from_nanos(1));
                }
                stamps.push(t);
            }
            for start in &stamps {
                let hits = stamps.iter().filter(| && t|t>=*start && t<*start+Duration::from_secs(60)).count();
                assert!(hits<=burst+rate);
            }
        }
    }

    #[test]
    fn scoped_notices() {
        let s = include_str!("../tests/fixtures/real_trip_luzern_milano_trimmed.xml");
        assert!(ojp_trips(s).unwrap()[0].notices[0].contains("Bauarbeiten"));
        let unrelated = s.replace("SituationFullRef", "Other");
        assert!(ojp_trips(&unrelated).unwrap()[0].notices.is_empty());
        let doc = xml(s).unwrap();
        let id = txt(nodes(doc.root(), "PtSituation").next().unwrap(), "SituationNumber");
        let notice =
            format!(
            "<PtSituation><SituationNumber>{id}</SituationNumber><TextualContent><SummaryContent><SummaryText \
            xml:lang=\"DE\">Zug</SummaryText></SummaryContent></TextualContent><TextualContent><SummaryContent>\
            <SummaryText xml:lang=\"EN\">Train</SummaryText></SummaryContent></TextualContent></PtSituation>");
        let src =
            format!(
            "<r>{notice}<TripResult><Trip><Leg><TimedLeg/></Leg><StartTime>2026-11-15T09:30</StartTime>\
            <EndTime>2026-11-15T09:50</EndTime><SituationFullRef><SituationNumber>{id}</SituationNumber>\
            </SituationFullRef></Trip></TripResult></r>");
        assert_eq!(ojp_trips(&src).unwrap()[0].notices, ["Train"]);
    }

    #[test]
    fn motis_backwards_and_missing_coordinates() {
        let data = read_json(include_bytes!("../tests/fixtures/motis_plan_zuerich_konstanz.json")).unwrap();
        let trips = motis_plan(&data, 4, true).unwrap();
        assert_eq!(trips.len(), 2);
        assert_eq!(hm(trips[0].end()), "10:50");
        assert_eq!(trips[1].rides.len(), 2);
        assert!(!trips[1].notices.is_empty());
        let mut s = Source::new("demo", false, false).unwrap();
        s.provider = "motis".into();
        assert_eq!(s.location(&Place::default()).unwrap_err().code, "no_coords");
    }
}

#[test]
fn cancelled_plan_releases_its_place() {
    use crate::sync::Queue;
    use std::time::{Duration, Instant};
    let queue = Queue::default();
    let first = queue.plan(|| false).unwrap();
    let start = Instant::now();
    let cancelled = queue.plan(|| start.elapsed() >= Duration::from_millis(50));
    assert!(cancelled.is_err());
    assert!(start.elapsed() < Duration::from_secs(2));
    drop(first);
    let _next = queue.plan(|| true).unwrap();
}
