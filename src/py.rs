//! Text, numbers, repr, sum, round and dates with the same rules as Python, so saved files and answers stay stable.
//! Nothing here is "improved": where Python does something surprising, this does the same.
use crate::json::Value;
use crate::unicode::{DIGIT_ZEROS, NOT_PRINTABLE};

/// A Python str: code points, which may include lone surrogates (JSON allows them).
pub type PyStr = Vec<u32>;
pub fn pystr(s: &str) -> PyStr {
    s.chars().map(u32::from).collect()
}

/// UTF-8 text, or None for a lone surrogate (Python raises UnicodeEncodeError there).
pub fn to_string(s: &[u32]) -> Option<String> {
    s.iter().map(|&c| char::from_u32(c)).collect()
}
/// str.isspace()
pub fn is_space(c: u32) -> bool {
    matches!(c,
        9..=13 | 28..=32 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a | 0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}

/// The value of a Unicode decimal digit (what \d matches).
pub fn digit(c: u32) -> Option<u32> {
    if c < 128 {
        return (48..=57).contains(&c).then(|| c - 48);
    }
    let i = DIGIT_ZEROS.partition_point(|&zero| zero <= c);
    let zero = *DIGIT_ZEROS.get(i.checked_sub(1)?)?;
    (c - zero < 10).then(|| c - zero)
}

fn is_printable(c: u32) -> bool {
    let i = NOT_PRINTABLE.partition_point(|&(first, _)| first <= c);
    i == 0 || NOT_PRINTABLE[i - 1].1 < c
}

/// What int() and float() do to a str before parsing: Unicode spaces and digits become ASCII, the rest of
/// non-ASCII becomes '?', then ASCII whitespace is stripped.
fn numeric_ascii(s: &[u32]) -> Vec<u8> {
    let t: Vec<u8> = s
        .iter()
        .map(|&c| {
            if c < 127 {
                c as u8
            } else if is_space(c) {
                b' '
            } else {
                digit(c).map_or(b'?', |d| b'0' + d as u8)
            }
        })
        .collect();
    let space = |b: &u8| matches!(b, 9..=13 | b' ');
    let start = t.iter().position(|b| !space(b)).unwrap_or(t.len());
    let end = t.iter().rposition(|b| !space(b)).map_or(start, |i| i + 1);
    t[start..end].to_vec()
}

/// Removes underscores that stand between two digits; None if one stands anywhere else.
fn drop_underscores(t: &[u8]) -> Option<String> {
    let mut out = String::with_capacity(t.len());
    for (i, &b) in t.iter().enumerate() {
        if b == b'_' {
            let between = i > 0 && t[i - 1].is_ascii_digit() && t.get(i + 1).is_some_and(u8::is_ascii_digit);
            if !between {
                return None;
            }
        } else {
            out.push(b as char);
        }
    }
    Some(out)
}
/// int(str). The result saturates at the ends of i64 (every user of it clamps or rejects such values).
pub fn int(s: &[u32]) -> Option<i64> {
    let t = drop_underscores(&numeric_ascii(s))?;
    let (negative, digits) = match t.as_bytes() {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        rest => (false, rest),
    };
    // More than 4300 digits is a ValueError in Python.
    if digits.is_empty() || digits.len() > 4300 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let n = digits.iter().fold(0i64, |n, b| n.saturating_mul(10).saturating_add(i64::from(b - b'0')));
    Some(if negative { -n } else { n })
}
/// float(str)
pub fn float(s: &[u32]) -> Option<f64> {
    let t = drop_underscores(&numeric_ascii(s))?;
    let body = t.strip_prefix(['+', '-']).unwrap_or(&t);
    let word = body.eq_ignore_ascii_case("inf") || body.eq_ignore_ascii_case("infinity")
        || body.eq_ignore_ascii_case("nan");
    if !word && !body.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-')) {
        return None;
    }
    t.parse().ok()
}
/// repr(float)
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".into();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let mut sci = format!("{f:e}");
    // Of two shortest texts that are equally near, Python takes the correctly rounded one (half to even).
    let count = sci.split('e').next().unwrap_or("").bytes().filter(u8::is_ascii_digit).count();
    let rounded = format!("{f:.*e}", count.saturating_sub(1));
    if rounded != sci && rounded.parse() == Ok(f) {
        sci = rounded;
    }
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let (sign, mantissa) = mantissa.strip_prefix('-').map_or(("", mantissa), |m| ("-", m));
    let digits: String = mantissa.chars().filter(|&c| c != '.').collect();
    let n = digits.len() as i32;
    let body = if !(-4..16).contains(&exp) {
        let head = &digits[..1];
        let tail = if n > 1 { format!(".{}", &digits[1..]) } else { String::new() };
        format!("{head}{tail}e{}{:02}", if exp < 0 { '-' } else { '+' }, exp.abs())
    } else if exp < 0 {
        format!("0.{}{digits}", "0".repeat((-exp - 1) as usize))
    } else if n <= exp + 1 {
        format!("{digits}{}.0", "0".repeat((exp + 1 - n) as usize))
    } else {
        format!("{}.{}", &digits[..(exp + 1) as usize], &digits[(exp + 1) as usize..])
    };
    format!("{sign}{body}")
}

fn str_repr(s: &[u32], out: &mut PyStr) {
    let quote = if s.contains(&39) && !s.contains(&34) { 34 } else { 39 };
    out.push(quote);
    for &c in s {
        let escaped = match c {
            9 => "\\t".to_string(),
            10 => "\\n".to_string(),
            13 => "\\r".to_string(),
            92 => "\\\\".to_string(),
            c if c == quote => format!("\\{}", char::from_u32(quote).unwrap_or('\'')),
            c if is_printable(c) => {
                out.push(c);
                continue;
            }
            c if c < 0x100 => format!("\\x{c:02x}"),
            c if c < 0x10000 => format!("\\u{c:04x}"),
            c => format!("\\U{c:08x}"),
        };
        out.extend(escaped.bytes().map(u32::from));
    }
    out.push(quote);
}

fn repr_into(v: &Value, out: &mut PyStr) {
    let text = |out: &mut PyStr, s: &str| out.extend(s.chars().map(u32::from));
    match v {
        Value::Null => text(out, "None"),
        Value::Bool(b) => text(out, if *b { "True" } else { "False" }),
        Value::Int(digits) => text(out, if &**digits == "-0" { "0" } else { digits }),
        Value::Float(f) => text(out, &float_repr(*f)),
        Value::Str(s) => str_repr(s, out),
        Value::List(items) => {
            text(out, "[");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    text(out, ", ");
                }
                repr_into(item, out);
            }
            text(out, "]");
        }
        Value::Dict(entries) => {
            text(out, "{");
            for (i, (key, item)) in entries.iter().enumerate() {
                if i > 0 {
                    text(out, ", ");
                }
                str_repr(key, out);
                text(out, ": ");
                repr_into(item, out);
            }
            text(out, "}");
        }
    }
}
/// repr(value) of something json.loads returned.
pub fn repr(v: &Value) -> PyStr {
    let mut out = Vec::new();
    repr_into(v, &mut out);
    out
}
/// str(value)
pub fn str_of(v: &Value) -> PyStr {
    match v {
        Value::Str(s) => s.clone(),
        other => repr(other),
    }
}
/// bool(value)
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Int(digits) => digits.bytes().any(|b| (b'1'..=b'9').contains(&b)),
        Value::Float(f) => *f != 0.0,
        Value::Str(s) => !s.is_empty(),
        Value::List(items) => !items.is_empty(),
        Value::Dict(entries) => !entries.is_empty(),
    }
}
/// round(x, n) for n >= 0: correctly rounded from the binary value, halves to even.
pub fn round_n(x: f64, n: usize) -> f64 {
    format!("{x:.n$}").parse().unwrap_or(x)
}

// ---- dates -----------------------------------------------------------------------------------------------------
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}
