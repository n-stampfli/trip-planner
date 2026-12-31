use std::sync::OnceLock;
use tz::{DateTime, UtcDateTime, TimeZone};

fn zone() -> tz::TimeZoneRef<'static> {
    static Z: OnceLock<TimeZone> = OnceLock::new();
    Z.get_or_init(||
        TimeZone::from_tz_data(include_bytes!("/usr/share/zoneinfo/Europe/Zurich")).unwrap()).as_ref()
}

pub(crate) fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

pub(crate) fn local(t: i64) -> DateTime {
    DateTime::from_timespec(t, 0, zone()).unwrap()
}

pub(crate) fn day(t: i64) -> String {
    let d = local(t);
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.month_day())
}

pub(crate) fn hm(t: i64) -> String {
    let d = local(t);
    format!("{:02}:{:02}", d.hour(), d.minute())
}

pub(crate) fn iso(t: i64) -> String {
    let d = local(t);
    format!("{}T{}:{:02}{:+03}:00", day(t), hm(t), d.second(), d.local_time_type().ut_offset()/3600)
}

pub(crate) fn utc(t: i64) -> String {
    let d = UtcDateTime::from_timespec(t, 0).unwrap();
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", d.year(), d.month(), d.month_day(), d.hour(), d.minute(),
        d.second())
}

pub(crate) fn parse_time(raw: &str) -> Option<i64> {
    if !raw.is_ascii() { return None }
    let (date, time) = raw.split_once(['T', ' ']).unwrap_or((raw, "00:00"));
    let date = date.replace('-', "");
    if date.len() != 8 { return None }
    let (y, m, d) = (date[..4].parse().ok()?, date[4..6].parse().ok()?,
        date[6..].parse().ok()?);
    if y < 1 { return None }
    let mut a = time.split_inclusive(['+', '-', 'Z']);
    let part = a.next()?;
    let mut hms = part.trim_end_matches(['+', '-', 'Z']).split([':', '.', ',']);
    let h = hms.next()?.parse().ok()?;
    let min = hms.next()?.parse().ok()?;
    let sec = hms.next().unwrap_or("0").parse().ok()?;
    let t = UtcDateTime::new(y, m, d, h, min, sec, 0).ok()?.unix_time();
    if part.ends_with('Z') {
        Some(t)
    } else if let Some(offset) = a.next() {
        let off = offset.replace(':', "");
        if off.len() != 4 { return None }
        let o = off[..2].parse::<i64>().ok()? * 3600 + off[2..].parse::<i64>().ok()? * 60;
        Some(if part.ends_with('+') { t - o } else { t + o })
    } else {
        let before = local(t - 43200).local_time_type().ut_offset() as i64;
        let after = local(t + 43200).local_time_type().ut_offset() as i64;
        Some(if local(t - before).local_time_type().ut_offset() as i64 == before ||
            after > before && local(t - after).local_time_type().ut_offset() as i64 != after {
            t - before
        } else { t - after })
    }
}

pub(crate) fn round(seconds: i64) -> i64 {
    (seconds as f64 / 60.).round_ties_even() as i64
}

// The public board includes the fractional clock in its update timestamps.
pub(crate) fn live_stamp() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let mut stamp = iso(t.as_secs() as i64);
    if t.subsec_micros() != 0 {
        stamp.insert_str(19, &format!(".{:06}", t.subsec_micros()));
    }
    stamp
}
