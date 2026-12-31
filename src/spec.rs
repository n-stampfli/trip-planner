use crate::{Msg, R, V, list, val, py, read_json, time::*};
use std::fs;

// Resolve plain YAML 1.1 scalars separately from quoted strings. In
// particular 08:00 stays text while 12:30 is a sexagesimal integer.
pub(crate) fn plain(s: &str) -> V {
    match s {
        "" | "~" | "null" | "Null" | "NULL" => return V::Null,
        "yes" | "Yes" | "YES" | "true" | "True" | "TRUE" | "on" | "On" | "ON"
        => return val(true),
        "no" | "No" | "NO" | "false" | "False" | "FALSE" | "off" | "Off" | "OFF" => return val(false),
        _ => (),
    }
    // For a float without an integer part, PyYAML requires an unsigned
    // point followed immediately by a digit. Check before stripping "_".
    let unsigned = s.strip_prefix(['-', '+']).unwrap_or(s);
    if let Some(tail) = unsigned.strip_prefix('.') {
        match tail {
            "inf" | "Inf" | "INF" => return val(if s.starts_with('-') { -f64::INFINITY } else { f64::INFINITY }),
            "nan" | "NaN" | "NAN" if s == unsigned => return val(f64::NAN),
            _ if s != unsigned || !tail.starts_with(|c: char| c.is_ascii_digit()) => return val(s),
            _ => (),
        }
    }
    let n = s.replace('_', "");
    let digits = n.strip_prefix(['-', '+']).unwrap_or(&n);
    if digits.starts_with(['-', '+']) || s.starts_with('_') { return val(s) }
    let sign = if n.starts_with('-') { -1 } else { 1 };
    if digits.contains(':') && digits.contains('.') {
        // PyYAML permits the decimal point only in the final sexagesimal field.
        let (whole, fraction) = unsigned.split_once('.').unwrap();
        let Some((hours, rest)) = whole.split_once(':') else { return val(s) };
        let numeric = |x: &str| x.bytes().all(|c| c.is_ascii_digit() || c == b'_');
        if !hours.starts_with(|c: char| c.is_ascii_digit()) || !numeric(hours) || !numeric(fraction) {
            return val(s)
        }
        let Ok(mut total) = hours.replace('_', "").parse::<f64>() else { return val(s) };
        for x in rest.split(':') {
            if x.len() > 2 || !x.bytes().all(|c| c.is_ascii_digit()) { return val(s) }
            let Ok(unit @ 0..=59) = x.parse::<u8>() else { return val(s) };
            total = total * 60.0 + f64::from(unit);
        }
        let f = format!("0.{}", fraction.replace('_', "")).parse::<f64>().unwrap();
        return val((total + f) * sign as f64)
    }
    let int = if let Some(x) = digits.strip_prefix("0x") {
        i64::from_str_radix(x, 16).ok()
    } else if let Some(x) = digits.strip_prefix("0b") {
        i64::from_str_radix(x, 2).ok()
    } else if digits.starts_with('0') {
        i64::from_str_radix(digits, 8).ok()
    } else if digits.contains(':') {
        let mut parts = digits.split(':');
        parts.next().and_then(|x| x.parse::<i64>().ok()).and_then(|v| parts.try_fold(v,
            |v, x| {
            let k = x.parse::<i64>().ok()?;
            if x.len() > 2 || k >= 60 { return None }
            v.checked_mul(60)?.checked_add(k)
        }))
    } else { digits.parse().ok() };
    if let Some(i) = int { return val(i * sign) }
    if digits.contains('.') && !digits.contains(':')
        && digits.split_once(['e', 'E']).is_none_or(|(_, e)|e.starts_with(['+', '-']))
        && let Ok(f) = n.parse::<f64>() { return val(f) }
    val(s)
}

// PyYAML indents a continuation of a quoted place name by four spaces.
// Adjacent spaces require double quotes so folding cannot consume them.
fn multiline_name(s: &str) -> String {
    let separator = |c| matches!(c, '\u{2028}' | '\u{2029}');
    if s.chars().any(char::is_control) || s.chars().zip(s.chars().skip(1)).any(|(a, b)| {
        (separator(a) && b == ' ') || (a == ' ' && separator(b))
    }) {
        return quoted(s)
    }
    let mut out = String::from("'");
    let mut after_break = false;
    for c in s.chars() {
        if after_break && !separator(c) { out.push_str("    "); }
        if c == '\'' { out.push(c); }
        out.push(c);
        after_break = separator(c);
    }
    out.push('\'');
    out
}

fn quoted(s: &str) -> String {
    val(s).compact().replace('\u{85}', "\\N").replace('\u{2028}', "\\L").replace('\u{2029}', "\\P")
}

// YAML 1.2 retains these characters and the indentation written by PyYAML.
// YAML 1.1 folds one NEL to a space and preserves subsequent line breaks.
fn folded(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    let mut continuation = false;
    while let Some(c) = chars.next() {
        match c {
            '\u{85}' | '\u{2028}' | '\u{2029}' => {
                while matches!(chars.peek(), Some(' ' | '\t')) { chars.next(); }
                if c != '\u{85}' {
                    out.push(c);
                } else if continuation {
                    out.push('\n');
                } else if !matches!(chars.peek(), Some('\u{85}' | '\u{2028}' | '\u{2029}')) {
                    out.push(' ');
                }
                continuation = true;
            }
            _ => {
                continuation = false;
                out.push(c);
            }
        }
    }
    out
}

fn yaml(text: &str) -> R<V> {
    use saphyr_parser::{Parser, Event::*, ScalarStyle};

    let mut stack: Vec<(V, Option<String>)> = vec![];
    let mut root = None;
    for ev in Parser::new_from_str(text) {
        if stack.len() > 48 {
            return Err(Msg::plain("YAML nesting too deep"))
        }
        let v = match ev.map_err(Msg::plain)?.0 {
            Scalar(x, style, _, tag) => if style == ScalarStyle::Plain && tag.is_none() {
                plain(&x)
            } else if style == ScalarStyle::SingleQuoted && x.contains(['\u{85}', '\u{2028}', '\u{2029}']) {
                val(folded(&x))
            } else { val(x.as_ref()) },
            SequenceStart(..) => {
                stack.push((V::List(vec![]), None));
                continue
            }
            MappingStart(..) => { stack.push((obj! {}, None)); continue }
            MappingEnd | SequenceEnd => stack.pop().ok_or_else(|| Msg::plain("Invalid YAML"))?.0,
            Alias(_) => return Err(Msg::plain("YAML aliases are unsupported")),
            _ => continue,
        };
        match stack.last_mut() {
            Some((V::List(a), _)) => a.push(v),
            Some((d, key)) => if let Some(k) = key.take() {
                d.set(&k, v)
            } else { *key = Some(v.string()) },
            None => if root.replace(v).is_some() {
                return Err(Msg::plain("Expected a single YAML document"))
            },
        }
    }
    Ok(root.unwrap_or(V::Null))
}

#[derive(Clone, Debug)]
pub(crate) struct Stop {
    pub(crate) name: String,
    pub(crate) stay: i64,
    pub(crate) walk: i64,
    pub(crate) fixed: Option<String>,
}

impl Stop {
    pub(crate) fn gap(&self) -> i64 { 60 * (self.stay + 2 * self.walk) }
}

#[derive(Clone, Debug)]
pub(crate) struct Spec {
    pub(crate) date: String,
    pub(crate) a: String,
    pub(crate) b: String,
    pub(crate) dep: Option<String>,
    pub(crate) arr: Option<String>,
    pub(crate) stops: Vec<Stop>,
    pub(crate) min: i64,
    pub(crate) max: Option<i64>,
    pub(crate) opt: bool,
}

fn clock(v: &V, field: &str) -> R<Option<String>> {
    if matches!(v, V::Null) { return Ok(None) }
    let error = || m!("time_format", field = field, got = v.repr());
    let (h, m) = if matches!(v, V::Int(_)|V::Bool(_)) {
        let x = v.num().ok_or_else(error)?;
        (x.div_euclid(60), x.rem_euclid(60))
    } else {
        let s = v.string();
        let mut p = s.trim().split(':');
        let mut num = || p.next().and_then(|x|
            py::int(&py::pystr(x))).ok_or_else(error);
        (num()?, num()?)
    };
    if !(0..24).contains(&h) || !(0..60).contains(&m) { return Err(error()) }
    Ok(Some(format!("{h:02}:{m:02}")))
}

fn number(v: &V, k: &str, default: i64) -> R<i64> {
    let Some(x) = v.get(k) else { return Ok(default) };
    x.num().filter(|i| i.unsigned_abs() <
    100000000).ok_or_else(|| {
        let ty = match x {
            V::Null => "NoneType",
            V::Dict(_) => "dict",
            V::List(_) => "list",
            _ => "",
        };
        let detail = if ty.is_empty() {
            format!("invalid literal for int() with base 10: {}", x.repr())
        } else {
            format!("int() argument must be a string, a bytes-like object or a real number, not '{ty}'")
        };
        m!("check_numbers", detail = detail)
    })
}

impl Spec {
    pub(crate) fn dt(&self, t: &str) -> i64 {
        parse_time(&format!("{}T{t}", self.date)).unwrap()
    }

    pub(crate) fn back(&self) -> bool { self.arr.is_some() && self.dep.is_none() }
    pub(crate) fn parse(v: &V, form: bool) -> R<Self> {
        if !v.dict() {
            return Err(m!(if form { "need_json" } else { "spec_mapping" }))
        }
        let a = v.at("start");
        let b = v.at("end");
        let stops = v.at("stops");
        let opt = v.at("options");
        if form {
            if a.s("place").trim().is_empty() {
                return Err(m!("need_place_start"))
            }
            if b.s("place").trim().is_empty() {
                return Err(m!("need_place_end"))
            }
            if stops.arr().len() > 8 { return Err(m!("max_stops", n = 8)) }
            for (i, s) in stops.arr().iter().enumerate() {
                if s.s("place").trim().is_empty() {
                    return Err(m!("stop_no_place", n = i+1))
                }
            }
        }
        let raw = v.get("date").ok_or_else(|| m!("spec_missing", field = "date"))?;
        let mut date = raw.string();
        if date.is_ascii() && date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) {
            date.insert(6, '-');
            date.insert(4, '-')
        }
        if date.len() != 10 || date.as_bytes()[4] != b'-' ||
            date.as_bytes()[7] != b'-' || parse_time(&date).is_none() {
            return Err(m!("date_format", got = raw.repr()))
        }
        for k in ["start", "end"] {
            if v.get(k).is_none() { return Err(m!("spec_missing", field = k)) }
            if v.at(k).get("place").is_none() {
                return Err(m!("spec_missing", field = "place"))
            }
        }
        if stops.yes() && !matches!(stops, V::List(_)) {
            return Err(m!(if form { "stop_no_place" } else { "stop_no_place_file" }, n = 1))
        }
        if opt.yes() && !opt.dict() {
            return Err(Msg::plain("options must be a mapping"))
        }
        let mut out = vec![];
        for (i, s) in stops.arr().iter().enumerate() {
            if s.get("place").is_none() {
                return Err(m!("stop_no_place_file", n = i+1))
            }
            out.push(Stop {
                name: s.s("place"),
                stay: number(s, "stay_min", 0)?,
                walk: number(s, "walk_buffer_min", 0)?,
                fixed: clock(s.at("fixed_arrival"),
                    &format!("stops[{}].fixed_arrival", i+1))?,
            })
        }
        Ok(Self {
            date,
            a: a.s("place"),
            b: b.s("place"),
            dep: clock(a.at("depart_after"), "start.depart_after")?,
            arr: clock(b.at("arrive_by"), "end.arrive_by")?,
            stops: out,
            min: number(opt, "min_transfer_min", 4)?,
            max: if matches!(opt.get("max_transfers"), Some(V::Null)) {
                None
            } else { Some(number(opt, "max_transfers", 3)?) },
            opt: opt.at("optimize_order").yes(),
        })
    }

    pub(crate) fn load(path: &str) -> R<Self> {
        let text = fs::read_to_string(path).map_err(|e|
            if e.kind() == std::io::ErrorKind::NotFound {
            Msg::plain(format!("[Errno 2] No such file or directory: {}", val(path).repr()))
        } else { e.into() })?;
        Self::parse(&if path.to_lowercase().ends_with(".json") {
            read_json(text.as_bytes())?
        } else { yaml(&text)? }, false)
    }
}

impl Spec {
    pub(crate) fn form(&self) -> V {
        obj! {
            "date": &self.date,
            "start": obj! {
                "place": &self.a,
                "depart_after": self.dep.as_ref() },
            "stops": list(self.stops.iter().map(|s| obj! {
                "place": &s.name,
                "stay_min": s.stay,
                "walk_buffer_min": s.walk,
                "fixed_arrival": s.fixed.as_ref() })),
            "end": obj! {
                "place": &self.b,
                "arrive_by": self.arr.as_ref() },
            "options": obj! {
                "min_transfer_min": self.min,
                "max_transfers": self.max,
                "optimize_order": self.opt }
        }
    }

    pub(crate) fn dump(&self) -> String {
        fn field(s: &str) -> String {
            if s.contains(['\u{2028}', '\u{2029}']) {
                return multiline_name(s)
            }
            if s.chars().any(char::is_control) { return quoted(s) }
            if s.is_empty() || s.trim() != s ||
                s.starts_with(['#', '&', '*', '!', '%', '@', '`', '|', '>',
                '[', ']', '{', '}', ',', '"', '\'']) || s.contains(" #") ||
                s.contains(": ") || s.ends_with(':') || s.starts_with("- ") || s.starts_with("? ") || matches!(s,
                    "?" | "-" | "<<" | "=") || s.starts_with("---") || s.starts_with("...")
                || !matches!(plain(s), V::Str(_)) || parse_time(s).is_some() {
                format!("'{}'", s.replace('\'', "''"))
            } else { s.into() }
        }
        let time = |s: &Option<String>| s.as_deref().map(field).unwrap_or("null".into());
        let mut text =
            format!("date: '{}'\nstart:\n  place: {}\n  depart_after: {}\nstops:{}\n", self.date, field(&self.a),
                time(&self.dep), if
            self.stops.is_empty() { " []" } else { "" });
        for s in &self.stops {
            text +=
            &format!("- place: {}\n  stay_min: {}\n  walk_buffer_min: {}\n  fixed_arrival: {}\n", field(&s.name),
                s.stay, s.walk, time(&s.fixed))
        }
        text +
            &format!(
                "end:\n  place: {}\n  arrive_by: {}\noptions:\n  min_transfer_min: {}\n  max_transfers: {}\n  \
                optimize_order: {}\n", field(&self.b), time(&self.arr), self.min,
                self.max.map(|x|x.to_string()).unwrap_or("null".into()), self.opt)
    }
}
