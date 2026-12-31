//! json.loads and json.dumps as Python does them: NaN and Infinity, integers of any size, lone surrogates,
//! UTF-8/16/32 input, key order, the float text of repr() and ASCII-only output with ", " and ": ".
use crate::py::{self, PyStr};
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Debug, Clone)]
pub enum Value {
    Null,
    Bool(bool),
    /// The digits as written (with "-"): Python integers have no size limit.
    Int(Box<str>),
    Float(f64),
    Str(PyStr),
    List(Vec<Value>),
    Dict(Vec<(PyStr, Value)>),
}

impl Value {
    pub fn int(n: i64) -> Self {
        Value::Int(n.to_string().into())
    }

    pub fn text(s: &str) -> Self {
        Value::Str(py::pystr(s))
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Dict(entries) => entries.iter().find(|(k, _)| k.iter().copied().eq(key.chars().map(u32::from)))
                .map(|e| &e.1),
            _ => None,
        }
    }
}

/// An object in the given order.
pub fn object<const N: usize>(entries: [(&str, Value); N]) -> Value {
    Value::Dict(entries.into_iter().map(|(k, v)| (py::pystr(k), v)).collect())
}

#[derive(Debug, PartialEq)]
pub enum Error {
    /// Not JSON: Python raises ValueError and answers 400.
    Invalid,
    /// Python crashes on this.
    TooDeep,
    TooLarge,
    /// A ValueError that is not a JSONDecodeError: its text (a bytes decoding error, too many digits).
    Message(String),
}
/// json.detect_encoding + bytes.decode(..., "surrogatepass")
fn decode(b: &[u8]) -> Result<PyStr, Error> {
    // `skip`: bytes of a BOM that the codec reads itself (positions in messages count them)
    let wide = |b: &[u8], skip: usize, size: usize, little: bool, name: &str| -> Result<PyStr, Error> {
        let data = &b[skip..];
        let whole = data.len() / size * size;
        if whole < data.len() {
            let at = skip + whole;
            let left = &b[at..];
            return Err(if left.len() == 1 {
                Error::Message(format!(
                    "'{name}' codec can't decode byte 0x{:02x} in position {at}: truncated data", left[0]))
            } else {
                Error::Message(format!("'{name}' codec can't decode bytes in position {at}-{}: truncated data",
                    b.len() - 1))
            });
        }
        let units = data.chunks(size).map(|c| {
            let fold = |v: u32, &x: &u8| (v << 8) | u32::from(x);
            if little { c.iter().rev().fold(0, fold) } else { c.iter().fold(0, fold) }
        });
        let mut out: PyStr = Vec::with_capacity(data.len() / size);
        if size == 4 {
            for (n, u) in units.enumerate() {
                if u > 0x10ffff {
                    let at = skip + n * 4;
                    return Err(Error::Message(format!(
                        "'{name}' codec can't decode bytes in position {at}-{}: code point not in range(0x110000)",
                        at + 3
                    )));
                }
                out.push(u);
            }
        } else {
            let mut units = units.peekable();
            while let Some(u) = units.next() {
                match units.peek() {
                    Some(&low) if (0xd800..0xdc00).contains(&u) && (0xdc00..0xe000).contains(&low) => {
                        units.next();
                        out.push(0x10000 + ((u - 0xd800) << 10) + (low - 0xdc00));
                    }
                    _ => out.push(u),
                }
            }
        }
        Ok(out)
    };
    if b.starts_with(&[0, 0, 0xfe, 0xff]) || b.starts_with(&[0xff, 0xfe, 0, 0]) {
        return wide(b, 4, 4, b[0] == 0xff, "utf-32");
    }
    if b.starts_with(&[0xfe, 0xff]) || b.starts_with(&[0xff, 0xfe]) {
        return wide(b, 2, 2, b[0] == 0xff, "utf-16");
    }
    if let Some(rest) = b.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return utf8(rest);
    }
    if b.len() >= 4 {
        if b[0] == 0 {
            return if b[1] != 0 { wide(b, 0, 2, false, "utf-16-be") } else { wide(b, 0, 4, false, "utf-32-be") };
        }
        if b[1] == 0 {
            return if b[2] != 0 || b[3] != 0 { wide(b, 0, 2, true, "utf-16-le") } else { wide(b, 0, 4, true,
                "utf-32-le") };
        }
    } else if b.len() == 2 {
        if b[0] == 0 {
            return wide(b, 0, 2, false, "utf-16-be");
        }
        if b[1] == 0 {
            return wide(b, 0, 2, true, "utf-16-le");
        }
    }
    utf8(b)
}

fn utf8_error(b: &[u8], start: usize, end: usize, why: &str) -> Error {
    let _ = b;
    if end - start == 1 {
        Error::Message(format!("'utf-8' codec can't decode byte 0x{:02x} in position {start}: {why}", b[start]))
    } else {
        Error::Message(format!("'utf-8' codec can't decode bytes in position {start}-{}: {why}", end - 1))
    }
}

/// UTF-8 as CPython decodes it with "surrogatepass" (encoded surrogates are let through), with its error texts.
fn utf8(b: &[u8]) -> Result<PyStr, Error> {
    let mut out: PyStr = Vec::with_capacity(b.len());
    let mut i = 0;
    let cont = |x: Option<&u8>| x.is_some_and(|&x| x & 0xc0 == 0x80);
    while i < b.len() {
        let c = b[i];
        if c < 0x80 {
            out.push(u32::from(c));
            i += 1;
            continue;
        }
        let rest = b.len() - i;
        match c {
            0xc2..=0xdf => {
                if rest < 2 {
                    return Err(utf8_error(b, i, b.len(), "unexpected end of data"));
                }
                if !cont(b.get(i + 1)) {
                    return Err(utf8_error(b, i, i + 1, "invalid continuation byte"));
                }
                out.push((u32::from(c & 0x1f) << 6) | u32::from(b[i + 1] & 0x3f));
                i += 2;
            }
            0xe0..=0xef => {
                // the second byte: E0 needs A0.., (ED may go to BF here: surrogatepass)
                let ok2 = |x: u8| if c == 0xe0 { (0xa0..=0xbf).contains(&x) } else { x & 0xc0 == 0x80 };
                if rest < 2 {
                    return Err(utf8_error(b, i, b.len(), "unexpected end of data"));
                }
                if !ok2(b[i + 1]) {
                    return Err(utf8_error(b, i, i + 1, "invalid continuation byte"));
                }
                //  an encoded surrogate: the strict decoder refuses it, "surrogatepass" takes it when all
                // three bytes are there
                if c == 0xed && b[i + 1] >= 0xa0 && !(rest >= 3 && cont(b.get(i + 2))) {
                    return Err(utf8_error(b, i, i + 1, "invalid continuation byte"));
                }
                if rest < 3 {
                    return Err(utf8_error(b, i, b.len(), "unexpected end of data"));
                }
                if !cont(b.get(i + 2)) {
                    return Err(utf8_error(b, i, i + 2, "invalid continuation byte"));
                }
                out.push((u32::from(c & 0x0f) << 12) | (u32::from(b[i + 1] & 0x3f) << 6) | u32::from(
                    b[i + 2] & 0x3f));
                i += 3;
            }
            0xf0..=0xf4 => {
                let ok2 = |x: u8| match c {
                    0xf0 => (0x90..=0xbf).contains(&x),
                    0xf4 => (0x80..=0x8f).contains(&x),
                    _ => x & 0xc0 == 0x80,
                };
                if rest < 2 {
                    return Err(utf8_error(b, i, b.len(), "unexpected end of data"));
                }
                if !ok2(b[i + 1]) {
                    return Err(utf8_error(b, i, i + 1, "invalid continuation byte"));
                }
                if rest < 3 {
                    return Err(utf8_error(b, i, b.len(), "unexpected end of data"));
                }
                if !cont(b.get(i + 2)) {
                    return Err(utf8_error(b, i, i + 2, "invalid continuation byte"));
                }
                if rest < 4 {
                    return Err(utf8_error(b, i, b.len(), "unexpected end of data"));
                }
                if !cont(b.get(i + 3)) {
                    return Err(utf8_error(b, i, i + 3, "invalid continuation byte"));
                }
                out.push(
                    (u32::from(c & 0x07) << 18)
                        | (u32::from(b[i + 1] & 0x3f) << 12)
                        | (u32::from(b[i + 2] & 0x3f) << 6)
                        | u32::from(b[i + 3] & 0x3f),
                );
                i += 4;
            }
            _ => return Err(utf8_error(b, i, i + 1, "invalid start byte")),
        }
    }
    Ok(out)
}

struct Parser<'a> {
    s: &'a [u32],
    i: usize,
    depth: usize,
    max_depth: usize,
    remaining: u32,
}

impl Parser<'_> {
    fn peek(&self) -> u32 {
        self.s.get(self.i).copied().unwrap_or(0)
    }

    fn is(&self, c: u8) -> bool {
        self.peek() == u32::from(c)
    }

    fn eat(&mut self, c: u8) -> bool {
        let found = self.is(c);
        self.i += usize::from(found);
        found
    }

    fn space(&mut self) {
        while matches!(self.peek(), 9 | 10 | 13 | 32) {
            self.i += 1;
        }
    }

    fn word(&mut self, w: &str) -> bool {
        let found = self.s[self.i..].len() >= w.len() && w.bytes().zip(&self.s[self.i..]).all(|(a,
            &b)| u32::from(a) == b);
        if found {
            self.i += w.len();
        }
        found
    }

    fn value(&mut self) -> Result<Value, Error> {
        self.remaining = self.remaining.checked_sub(1).ok_or(Error::TooLarge)?;
        match char::from_u32(self.peek()).unwrap_or('\0') {
            '"' => Ok(Value::Str(self.string()?)),
            '{' => self.nested(Self::dict),
            '[' => self.nested(Self::list),
            _ if self.word("null") => Ok(Value::Null),
            _ if self.word("true") => Ok(Value::Bool(true)),
            _ if self.word("false") => Ok(Value::Bool(false)),
            _ if self.word("NaN") => Ok(Value::Float(f64::NAN)),
            _ if self.word("Infinity") => Ok(Value::Float(f64::INFINITY)),
            _ if self.word("-Infinity") => Ok(Value::Float(f64::NEG_INFINITY)),
            _ => self.number(),
        }
    }

    fn nested(&mut self, read: fn(&mut Self) -> Result<Value, Error>) -> Result<Value, Error> {
        self.depth += 1;
        if self.depth > self.max_depth {
            return Err(Error::TooDeep);
        }
        self.i += 1;
        let value = read(self);
        self.depth -= 1;
        value
    }

    fn list(&mut self) -> Result<Value, Error> {
        let mut items = Vec::new();
        self.space();
        if self.eat(b']') {
            return Ok(Value::List(items));
        }
        loop {
            self.space();
            items.push(self.value()?);
            self.space();
            if self.eat(b']') {
                // A body holds up to 180,000 small lists and objects: spare room in each would add up.
                items.shrink_to_fit();
                return Ok(Value::List(items));
            }
            if !self.eat(b',') {
                return Err(Error::Invalid);
            }
        }
    }
    /// A repeated key keeps its first position and takes the last value.
    fn dict(&mut self) -> Result<Value, Error> {
        let mut entries: Vec<(PyStr, Value)> = Vec::new();
        let mut seen: HashMap<PyStr, usize> = HashMap::new();
        self.space();
        if self.eat(b'}') {
            return Ok(Value::Dict(entries));
        }
        loop {
            self.space();
            if !self.is(b'"') {
                return Err(Error::Invalid);
            }
            let key = self.string()?;
            self.space();
            if !self.eat(b':') {
                return Err(Error::Invalid);
            }
            self.space();
            let value = self.value()?;
            match seen.get(&key) {
                Some(&at) => entries[at].1 = value,
                None => {
                    seen.insert(key.clone(), entries.len());
                    entries.push((key, value));
                }
            }
            self.space();
            if self.eat(b'}') {
                entries.shrink_to_fit();
                return Ok(Value::Dict(entries));
            }
            if !self.eat(b',') {
                return Err(Error::Invalid);
            }
        }
    }

    fn hex4(&self, at: usize) -> Option<u32> {
        let part = self.s.get(at..at + 4)?;
        part.iter().try_fold(0, |v, &c| Some(v * 16 + char::from_u32(c)?.to_digit(16)?))
    }

    fn string(&mut self) -> Result<PyStr, Error> {
        self.i += 1;
        let mut out = Vec::new();
        loop {
            let c = *self.s.get(self.i).ok_or(Error::Invalid)?;
            self.i += 1;
            match c {
                34 => {
                    out.shrink_to_fit();
                    return Ok(out);
                }
                0..32 => return Err(Error::Invalid),
                92 => {
                    let e = *self.s.get(self.i).ok_or(Error::Invalid)?;
                    self.i += 1;
                    out.push(match char::from_u32(e) {
                        Some('"') => 34,
                        Some('\\') => 92,
                        Some('/') => 47,
                        Some('b') => 8,
                        Some('f') => 12,
                        Some('n') => 10,
                        Some('r') => 13,
                        Some('t') => 9,
                        Some('u') => {
                            let mut u = self.hex4(self.i).ok_or(Error::Invalid)?;
                            self.i += 4;
                            if (0xd800..0xdc00).contains(&u) && self.s.get(self.i..self.i + 2) == Some(&[92, 117]) {
                                let low = self.hex4(self.i + 2).ok_or(Error::Invalid)?;
                                if (0xdc00..0xe000).contains(&low) {
                                    u = 0x10000 + ((u - 0xd800) << 10) + (low - 0xdc00);
                                    self.i += 6;
                                }
                            }
                            u
                        }
                        _ => return Err(Error::Invalid),
                    });
                }
                c => out.push(c),
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while (48..=57).contains(&self.peek()) {
            self.i += 1;
        }
        self.i - start
    }

    fn number(&mut self) -> Result<Value, Error> {
        let start = self.i;
        self.eat(b'-');
        if !self.eat(b'0') && self.digits() == 0 {
            return Err(Error::Invalid);
        }
        let mut float = false;
        let mark = self.i;
        if self.eat(b'.') {
            if self.digits() > 0 {
                float = true;
            } else {
                self.i = mark;
            }
        }
        let mark = self.i;
        if self.eat(b'e') || self.eat(b'E') {
            if !self.eat(b'-') {
                self.eat(b'+');
            }
            if self.digits() > 0 {
                float = true;
            } else {
                self.i = mark;
            }
        }
        let text: String = self.s[start..self.i].iter().map(|&c| c as u8 as char).collect();
        if float {
            text.parse().map(Value::Float).map_err(|_| Error::Invalid)
        } else if text.trim_start_matches('-').len() > 4300 {
            // Python's limit for int from text: a ValueError that is no JSONDecodeError
            Err(Error::Message(format!(
                "Exceeds the limit (4300 digits) for integer string conversion: value has {} digits; use \
                    sys.set_int_max_str_digits() to increase the limit",
                text.trim_start_matches('-').len()
            )))
        } else {
            Ok(Value::Int(if text == "-0" { "0".into() } else { text.into() }))
        }
    }
}
/// json.loads(bytes), giving up (TooDeep) beyond `max_depth` levels of lists and objects. The parser itself
/// counts them, so nothing in a text or an encoding can make the value deeper than the limit.
pub fn loads_within(bytes: &[u8], max_depth: usize) -> Result<Value, Error> {
    let s = decode(bytes)?;
    let mut p = Parser { s: &s, i: 0, depth: 0, max_depth, remaining: u32::MAX };
    p.space();
    let value = p.value()?;
    p.space();
    if p.i == s.len() { Ok(value) } else { Err(Error::Invalid) }
}
/// json.load(f) of a file opened as UTF-8 text: no encoding detection, a BOM is an error, bad UTF-8 is a ValueError.
pub fn loads_text(bytes: &[u8], max_depth: usize, remaining: u32) -> Result<Value, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::Invalid)?;
    let s = py::pystr(text);
    if s.first() == Some(&0xfeff) {
        return Err(Error::Invalid);
    }
    let mut p = Parser { s: &s, i: 0, depth: 0, max_depth, remaining };
    p.space();
    let value = p.value()?;
    p.space();
    if p.i == s.len() { Ok(value) } else { Err(Error::Invalid) }
}

// / The text of a string as json.dump(ensure_ascii=False) writes it; false for a lone surrogate (it cannot be

// written).
fn write_str_raw(s: &[u32], out: &mut String) -> bool {
    out.push('"');
    for &c in s {
        match c {
            34 => out.push_str("\\\""),
            92 => out.push_str("\\\\"),
            8 => out.push_str("\\b"),
            12 => out.push_str("\\f"),
            10 => out.push_str("\\n"),
            13 => out.push_str("\\r"),
            9 => out.push_str("\\t"),
            0..32 => {
                let _ = write!(out, "\\u{c:04x}");
            }
            _ => match char::from_u32(c) {
                Some(ch) => out.push(ch),
                None => return false,
            },
        }
    }
    out.push('"');
    true
}

/// Why json.dump(indent=2, ensure_ascii=False) cannot write a value.
#[derive(Debug, PartialEq)]
pub enum DumpError {
    /// RecursionError
    TooDeep,
    /// UnicodeEncodeError: a lone surrogate
    Surrogate,
}

// None for Flask, an empty indentation for flat cache files, spaces for pretty output.
fn newline(out: &mut String, indent: Option<&str>, depth: usize) {
    if let Some(unit) = indent && !unit.is_empty() {
        out.push('\n');
        out.push_str(&unit.repeat(depth));
    }
}

fn pretty(v: &Value, out: &mut String, depth: usize, indent: Option<&str>) -> Result<(), DumpError> {
    match v {
        Value::Str(s) => {
            if !write_str_raw(s, out) {
                return Err(DumpError::Surrogate);
            }
        }
        Value::List(items) => {
            if depth >= DUMPS_DEPTH {
                return Err(DumpError::TooDeep);
            }
            if items.is_empty() {
                out.push_str("[]");
                return Ok(());
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    if indent == Some("") { out.push(' '); }
                }
                newline(out, indent, depth+1);
                pretty(item, out, depth + 1, indent)?;
            }
            newline(out, indent, depth);
            out.push(']');
        }
        Value::Dict(entries) => {
            if depth >= DUMPS_DEPTH {
                return Err(DumpError::TooDeep);
            }
            if entries.is_empty() {
                out.push_str("{}");
                return Ok(());
            }
            out.push('{');
            for (i, (key, item)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                    if indent == Some("") { out.push(' '); }
                }
                newline(out, indent, depth+1);
                if !write_str_raw(key, out) {
                    return Err(DumpError::Surrogate);
                }
                out.push_str(if indent.is_some(){": "}else{":"});
                pretty(item, out, depth + 1, indent)?;
            }
            newline(out, indent, depth);
            out.push('}');
        }
        other => {
            write(other, out, depth);
        }
    }
    Ok(())
}

fn write_str(s: &[u32], out: &mut String) {
    out.push('"');
    for &c in s {
        match c {
            34 => out.push_str("\\\""),
            92 => out.push_str("\\\\"),
            8 => out.push_str("\\b"),
            12 => out.push_str("\\f"),
            10 => out.push_str("\\n"),
            13 => out.push_str("\\r"),
            9 => out.push_str("\\t"),
            32..127 => out.push(c as u8 as char),
            0x10000.. => {
                let v = c - 0x10000;
                let _ = write!(out, "\\u{:04x}\\u{:04x}", 0xd800 + (v >> 10), 0xdc00 + (v & 0x3ff));
            }
            _ => {
                let _ = write!(out, "\\u{c:04x}");
            }
        }
    }
    out.push('"');
}

/// Python's json.dumps gives up (RecursionError) when lists and objects lie this deep.
pub const DUMPS_DEPTH: usize = 9990;

fn write(v: &Value, out: &mut String, depth: usize) -> bool {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Int(digits) => out.push_str(digits),
        Value::Float(f) if f.is_nan() => out.push_str("NaN"),
        Value::Float(f) if f.is_infinite() => out.push_str(if *f > 0.0 { "Infinity" } else { "-Infinity" }),
        Value::Float(f) => out.push_str(&py::float_repr(*f)),
        Value::Str(s) => write_str(s, out),
        Value::List(items) => {
            if depth >= DUMPS_DEPTH {
                return false;
            }
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                if !write(item, out, depth + 1) {
                    return false;
                }
            }
            out.push(']');
        }
        Value::Dict(entries) => {
            if depth >= DUMPS_DEPTH {
                return false;
            }
            out.push('{');
            for (i, (key, item)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                write_str(key, out);
                out.push_str(": ");
                if !write(item, out, depth + 1) {
                    return false;
                }
            }
            out.push('}');
        }
    }
    true
}
/// json.dumps(value); None where Python raises RecursionError.
pub fn dumps(v: &Value) -> Option<String> {
    let mut out = String::new();
    write(v, &mut out, 0).then_some(out)
}

pub fn render(v: &Value, indent: Option<&str>) -> String {
    let mut s = String::new();
    if pretty(v, &mut s, 0, indent).is_err() {
        return dumps(v).unwrap_or_default()
    }
    s
}
