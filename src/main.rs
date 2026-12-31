use json::Value as V;

type R<T> = Result<T, Msg>;

#[derive(Clone, Debug, Default)]
struct Msg {
    code: String,
    en: String,
    de: String,
}

impl Msg {
    fn new(code: &str, args: &[(&str, String)]) -> Self {
        let (en, de) = catalog::templates(code);
        let render = |s: &str| {
            let mut parts = s.split('{');
            let mut out = parts.next().unwrap().to_owned();
            for p in parts {
                if let Some((k, tail)) = p.split_once('}') {
                    if let Some((_, v)) = args.iter().find(|a| a.0 == k) {
                        out.push_str(v)
                    }
                    out.push_str(tail)
                }
            }
            out
        };
        Self { code: code.into(), en: render(en), de: render(de) }
    }

    fn plain(s: impl ToString) -> Self {
        let en = s.to_string();
        Self { de: en.clone(), en, ..Self::default() }
    }

    fn languages(&self) -> V {
        json::object([("en", V::text(&self.en)), ("de", V::text(&self.de))])
    }
}

impl From<std::io::Error> for Msg {
    fn from(e: std::io::Error) -> Self { Self::plain(e) }
}

macro_rules! m {
    ($code:expr $(, $key:ident = $value:expr)*) => {
        crate::Msg::new($code, &[$((stringify!($key), ($value).to_string())),*])
    };
}

macro_rules! obj {
    ($($key:literal: $value:expr),* $(,)?) => {
        crate::json::object([$(($key, crate::val($value))),*])
    };
}

fn val(x: impl Into<V>) -> V { x.into() }

impl From<String> for V {
    fn from(x: String) -> Self { Self::text(&x) }
}

impl From<&str> for V {
    fn from(x: &str) -> Self { Self::text(x) }
}

impl From<&String> for V {
    fn from(x: &String) -> Self { Self::text(x) }
}

impl From<bool> for V {
    fn from(x: bool) -> Self { Self::Bool(x) }
}

impl From<i64> for V {
    fn from(x: i64) -> Self { Self::int(x) }
}

impl From<usize> for V {
    fn from(x: usize) -> Self { Self::int(x as i64) }
}

impl From<f64> for V {
    fn from(x: f64) -> Self { Self::Float(x) }
}
impl<T: Into<V>> From<Option<T>> for V {
    fn from(x: Option<T>) -> Self { x.map(val).unwrap_or(V::Null) }
}

fn list(it: impl IntoIterator<Item = V>) -> V {
    V::List(it.into_iter().collect())
}

impl V {
    fn at(&self, k: &str) -> &Self { self.get(k).unwrap_or(&V::Null) }
    fn set(&mut self, k: &str, x: impl Into<V>) {
        if let V::Dict(d) = self {
            let key = py::pystr(k);
            if let Some(e) = d.iter_mut().find(|e| e.0 == key) {
                e.1 = x.into()
            } else { d.push((key, x.into())) }
        }
    }

    fn string(&self) -> String {
        py::to_string(&py::str_of(self)).unwrap_or_default()
    }

    fn repr(&self) -> String {
        py::to_string(&py::repr(self)).unwrap_or_default()
    }

    fn s(&self, k: &str) -> String {
        self.get(k).map(V::string).unwrap_or_default()
    }

    fn first(&self, keys: &[&str]) -> String {
        keys.iter().find_map(|k| self.get(k).filter(|v|
            v.yes()).map(V::string)).unwrap_or_default()
    }

    fn yes(&self) -> bool { py::truthy(self) }
    fn arr(&self) -> &[V] { if let V::List(a) = self { a } else { &[] } }
    fn dict(&self) -> bool { matches!(self, V::Dict(_)) }
    fn num(&self) -> Option<i64> {
        match self {
            V::Bool(b) => Some(*b as i64),
            V::Float(f) if f.is_finite() => Some(*f as i64),
            V::Str(s) => py::int(s),
            V::Int(s) => s.parse().ok(),
            _ => None,
        }
    }

    fn float(&self) -> Option<f64> { py::float(&py::str_of(self)) }
    fn compact(&self) -> String { json::render(self, None) }
}

fn read_json(b: &[u8]) -> R<V> {
    json::loads_within(b,
        48).map_err(|_| Msg::plain("Invalid or deeply nested JSON"))
}

fn env(k: &str) -> String { std::env::var(k).unwrap_or_default() }
mod catalog;
mod cli;
mod demo;
mod http;
mod json;
mod motis;
mod network;
mod ojp;
mod output;
mod planner;
mod py;
mod service;
mod spec;
mod stations;
mod sync;
mod time;
mod unicode;
mod web;
mod webdate;

#[cfg(test)]
#[path = "unit.rs"]
mod unit;

fn main() { cli::main() }
