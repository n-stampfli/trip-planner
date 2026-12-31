use crate::{R, val, service::Source, planner::*, time::*};
use std::collections::HashMap;

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub(crate) fn reference(p: &Place) -> String {
    let pos = if p.id.is_empty() {
        format!("<GeoPosition><siri:Longitude>{}</siri:Longitude><siri:Latitude>{}</siri:Latitude></GeoPosition>",
            val(p.lon).string(), val(p.lat).string())
    } else { format!("<StopPlaceRef>{}</StopPlaceRef>", escape(&p.id)) };
    format!("<PlaceRef>{pos}<Name><Text>{}</Text></Name></PlaceRef>", escape(&p.name))
}

pub(crate) fn envelope(kind: &str, id: &str, body: String) -> String {
    let stamp = utc(now());
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<OJP xmlns=\"http://www.vdv.de/ojp\" \
        xmlns:siri=\"http://www.siri.org.uk/siri\" version=\"2.0\"><OJPRequest><siri:ServiceRequest>\
        <siri:RequestTimestamp>{stamp}</siri:RequestTimestamp><siri:RequestorRef>tripplanner_prod\
        </siri:RequestorRef><OJP{kind}Request><siri:RequestTimestamp>{stamp}</siri:RequestTimestamp>\
        <siri:MessageIdentifier>{id}-1</siri:MessageIdentifier>{body}</OJP{kind}Request></siri:ServiceRequest>\
        </OJPRequest></OJP>")
}

type Node<'a> = roxmltree::Node<'a, 'a>;

fn find<'a>(n: Node<'a>, path: &str) -> Option<Node<'a>> {
    path.split('/').try_fold(n,
        |n, k| n.children().find(|e| e.tag_name().name() == k))
}

pub(crate) fn txt(n: Node, paths: &str) -> String {
    paths.split('|').find_map(|path| find(n,
        path)?.text().map(str::trim).filter(|v| !v.is_empty())).unwrap_or("").into()
}

pub(crate) fn nodes<'a>(n: Node<'a>, k: &'static str) -> impl Iterator<Item = Node<'a>> {
    n.descendants().filter(move |e| e.tag_name().name() == k)
}

pub(crate) fn xml(s: &str) -> R<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions {
        nodes_limit: crate::network::MAX_NODES,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(s, options).map_err(|e| match e {
        roxmltree::Error::NodesLimitReached => m!("answer_too_large"),
        _ => m!("bad_xml", detail = e),
    })?;
    if let Some(e) = nodes(doc.root(), "ErrorCondition").next() {
        let mut detail = txt(e, "Description|OtherError/Text");
        if detail.is_empty() {
            detail = s[e.range()].chars().take(200).collect()
        }
        return Err(m!("ojp_error", detail = detail))
    }
    Ok(doc)
}

fn call(n: Node, k: &str) -> Call {
    let planned = parse_time(&txt(n, &format!("{k}/TimetabledTime")));
    Call {
        name: txt(n, "StopPointName/Text"),
        platform: txt(n, "EstimatedQuay/Text|PlannedQuay/Text"),
        time: parse_time(&txt(n,
            &format!("{k}/EstimatedTime"))).or(planned),
        planned,
    }
}

pub(crate) fn duration(s: &str) -> Option<f64> {
    let mut s = s.strip_prefix('P')?;
    let mut total = 0.;
    for (k, f) in
    [('D', 1440.), ('T', 0.), ('H', 60.), ('M', 1.), ('S', 1. / 60.)] {
        if let Some((n, tail)) = s.split_once(k) {
            if k != 'T' {
                total += n.parse::<f64>().ok()? * f
            } else if !n.is_empty() { return None }
            s = tail
        } else if k == 'T' && !s.is_empty() { return None }
    }
    s.is_empty().then_some(total)
}

pub(crate) fn ojp_trips(s: &str) -> R<Vec<Trip>> {
    let doc = xml(s)?;
    let mut notices = HashMap::new();
    for sit in nodes(doc.root(), "PtSituation") {
        let id = txt(sit, "SituationNumber");
        if id.is_empty() { continue }
        if let Some((_, text)) = nodes(sit,
            "TextualContent").filter_map(|c| {
            let el = find(c, "SummaryContent/SummaryText")?;
            let summary = el.text()?.trim();
            if summary.is_empty() { return None }
            let lang = el.attribute(("http://www.w3.org/XML/1998/namespace",
                "lang")).unwrap_or("").to_lowercase();
            Some((["en", "de", "fr",
                "it"].iter().position(|&l| l == lang).unwrap_or(4),
                format!("{summary} {}", txt(c, "ReasonContent/ReasonText")).trim().to_owned()))
        }).min_by_key(|x| x.0) {
            notices.insert(id, text);
        }
    }
    let mut out = vec![];
    for tr in nodes(doc.root(), "TripResult").filter_map(|e| find(e, "Trip")) {
        let mut t = Trip::default();
        for l in tr.children().filter(|e| e.tag_name().name() == "Leg") {
            if let Some(n) = find(l, "TimedLeg") {
                let a = call(find(n, "LegBoard").unwrap_or(n), "ServiceDeparture");
                let b = call(find(n, "LegAlight").unwrap_or(n), "ServiceArrival");
                t.rides.push(Ride {
                    a,
                    b,
                    line: txt(n,
                        "Service/PublishedServiceName/Text|Service/Mode/ShortName/Text|Service/Mode/Name/Text"),
                    dir: txt(n, "Service/DestinationText/Text"),
                })
            } else if find(l, "ContinuousLeg").is_some() && let Some(d) =
                duration(&txt(l, "ContinuousLeg/Duration|Duration")) {
                t.walks.push((t.rides.len(), d))
            }
        }
        let Some(first) = t.rides.first() else { continue };
        let last = t.rides.last().unwrap();
        t.start_time = parse_time(&txt(tr, "StartTime"));
        t.end_time = parse_time(&txt(tr, "EndTime"));
        if first.a.time.or(t.start_time).is_none() || last.b.time.or(t.end_time).is_none() {
            continue
        }
        for e in nodes(tr, "SituationFullRef") {
            if let Some(text) = notices.get(&txt(e, "SituationNumber")) && !t.notices.contains(text) {
                t.notices.push(text.clone())
            }
        }
        out.push(t)
    }
    Ok(out)
}

impl Source {
    pub(crate) fn ojp_lookup(&mut self, q: &str, n: i64, stops: bool) -> R<Vec<(Place, f64)>> {
        let typ = if stops { "<Type>stop</Type>" } else { "" };
        let body = envelope("LocationInformation", "LIR",
            format!(
                "<InitialInput><Name>{}</Name></InitialInput><Restrictions>{typ}<NumberOfResults>{n}\
                </NumberOfResults></Restrictions>", escape(q)));
        let s = self.post(body)?;
        let doc = xml(&s)?;
        let mut out = vec![];
        for p in nodes(doc.root(), "PlaceResult") {
            let name = txt(p, "Place/StopPlace/StopPlaceName/Text|Place/Name/Text");
            if !name.is_empty() {
                out.push((Place {
                    name,
                    id: txt(p, "Place/StopPlace/StopPlaceRef"),
                    lat: txt(p, "Place/GeoPosition/Latitude").parse().ok(),
                    lon: txt(p, "Place/GeoPosition/Longitude").parse().ok(),
                    source: "ojp".into(),
                }, txt(p, "Probability").parse().unwrap_or(0.)))
            }
        }
        Ok(out)
    }

    pub(crate) fn departures(&mut self, p: &Place, t: i64, n: i64) -> R<Vec<Departure>> {
        let s = self.post(envelope("StopEvent", "SER",
            format!(
                "<Location>{}<DepArrTime>{}</DepArrTime></Location><Params><NumberOfResults>{n}</NumberOfResults>\
                <StopEventType>departure</StopEventType><UseRealtimeData>full</UseRealtimeData></Params>",
                reference(p), utc(t))))?;
        let doc = xml(&s)?;
        let mut out = vec![];
        for e in nodes(doc.root(), "StopEventResult") {
            let Some(c) = nodes(e,
                "ThisCall").find_map(|x| find(x, "CallAtStop")) else { continue };
            let a = call(c, "ServiceDeparture");
            if a.time.is_none() { continue }
            let srv = nodes(e, "Service").next().unwrap_or(e);
            out.push(Departure {
                ride: Ride {
                    a,
                    line: txt(srv,
                        "PublishedServiceName/Text|PublishedLineName/Text|Mode/ShortName/Text"),
                    dir: txt(srv, "DestinationText/Text"),
                        ..Default::default()
                },
                cancelled: txt(srv,
                    "Cancelled").eq_ignore_ascii_case("true"),
            })
        }
        out.sort_by_key(|d| d.ride.a.time);
        Ok(out)
    }
}
