use crate::{Msg, R, V, env, json, val, py, list, read_json, http, sync, webdate};
use crate::{planner::*, service::*, spec::Spec, time::*, network::Deadline, cli::{provider, wrong}};
use std::{fs, path::Path, collections::HashMap, io::Read, sync::Arc, time::{Duration, Instant}};
use http::{Request, Response, Body, Reply};
use std::sync::Mutex;
use sync::lock;

const HTML: &str = "text/html; charset=utf-8";
const LAST: &str = ".cache/last_plan.json";

fn reply(status: u16, typ: &str, data: impl Into<Vec<u8>>) -> Response {
    let data = data.into();
    Response {
        status,
        headers: vec![
            ("Content-Type", typ.into()),
            ("Content-Length", data.len().to_string()),
            ("Cache-Control", "no-store".into()),
            ("X-Content-Type-Options", "nosniff".into()),
            (
                "Content-Security-Policy",
                "default-src 'self'; img-src 'self' data:; style-src 'self'; font-src 'self'".into(),
            ),
        ],
        body: Body::Bytes(data),
    }
}

impl Response {
    fn header(mut self, k: &'static str, v: impl Into<String>) -> Self {
        self.headers.push((k, v.into()));
        self
    }
}

fn json_reply(v: V) -> Response {
    reply(200, "application/json", v.compact() + "\n")
}

fn error(e: Msg) -> Response {
    let mut v = obj! {
        "error": &e.en,
        "error_i18n": e.languages() };
    if !e.code.is_empty() { v.set("code", &e.code) }
    let status = match e.code.as_str() {
        "no_ics" | "plan_again" | "trip_not_found" => 404,
        "exists" => 409,
        "key_missing" | "contact_missing" | "provider_busy" => 503,
        "answer_too_large" => 502,
        "request_timeout" | "auth_rejected" | "net_ojp" | "busy_ojp" | "unexpected_ojp" |
            "bad_xml" | "ojp_error" | "daily_limit" | "net_motis" |
            "busy_motis" | "http_motis" | "http_motis_msg" |
            "bad_json_motis" | "no_coords" | "motis_unknown" | "place_not_found" | "too_many_free" => 502,
        _ => 400,
    };
    reply(status, "application/json", v.compact() + "\n")
}

fn page(status: u16) -> Response {
    let (title, desc) = if status == 404 {
        ("Not Found",
            "The requested URL was not found on the server. If you entered the URL manually please check your \
                spelling and try again.")
    } else {
        ("Method Not Allowed",
            "The method is not allowed for the requested URL.")
    };
    reply(status, HTML,
        format!(
            "<!doctype html>\n<html lang=en>\n<title>{status} {title}</title>\n<h1>{title}</h1>\n<p>{desc}</p>\n"))
}

fn decode(s: &str) -> String {
    let mut b = vec![];
    let mut it = s.as_bytes();
    while let Some((&c, tail)) = it.split_first() {
        it = tail;
        if c == b'%' && it.len() >= 2 && let (Some(a), Some(d)) =
            ((it[0] as char).to_digit(16), (it[1] as char).to_digit(16)) {
            b.push((a * 16 + d) as u8);
            it = &it[2..]
        } else { b.push(c) }
    }
    String::from_utf8_lossy(&b).into()
}

fn auth(header: &str, pw: &str) -> bool {
    let Some((scheme, v)) = header.split_once(' ') else { return false };
    if !scheme.eq_ignore_ascii_case("basic") { return false }
    let mut raw = vec![];
    let (mut left, mut bits) = (0u32, 0);
    for c in v.trim().bytes() {
        let x = match c {
            b'A'..=b'Z' => c - 65,
            b'a'..=b'z' => c - 71,
            b'0'..=b'9' => c + 4,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return false,
        };
        left = (left << 6) | x as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; raw.push((left >> bits) as u8) }
    }
    let Ok(s) = std::str::from_utf8(&raw) else { return false };
    let Some((_, got)) = s.split_once(':') else { return false };
    pw.len() == got.len() && pw.bytes().zip(got.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// Origins that may read /launcher-status from a start page: PLANNER_CORS_ORIGINS, comma separated, exact match.
fn cors_allowed(setting: &str, origin: &str) -> bool {
    setting.split(',').map(str::trim).any(|x| !x.is_empty() && x == origin)
}

fn static_file(name: &str, req: &Request) -> Option<Response> {
    use std::io::{Seek, SeekFrom};

    if name.split('/').any(|p| matches!(p, "" | "." | "..")) || name.chars().any(char::is_control) {
        return None
    }
    let root =
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/web")).canonicalize().ok()?;
    let path = root.join(name).canonicalize().ok()?;
    if !path.starts_with(root) || !path.is_file() { return None }
    let mut file = fs::File::open(&path).ok()?;
    let meta = file.metadata().ok()?;
    let size = meta.len();
    let mtime = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
    let mut a = 1u32;
    let mut b = 0u32;
    for c in path.as_os_str().as_encoded_bytes() {
        a = (a + *c as u32) % 65521;
        b = (a + b) % 65521
    }
    let etag = format!("\"{}-{size}-{}\"", py::float_repr(mtime), b*65536+a);
    let modified = webdate::format(mtime as i64);
    let typ = match name.rsplit('.').next()? {
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "html" => HTML,
        "png" => "image/png",
        "txt" => "text/plain; charset=utf-8",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    };
    let mut r = reply(200, typ,
        "").header("Content-Disposition",
        format!("inline; filename={}", path.file_name()?.to_str()?)).header("ETag",
        &etag);
    if req.header("if-none-match").map_or_else(||
        req.header("if-modified-since") == Some(&modified),
        |x| x == etag || x == "*") {
        r.status = 304;
        r.headers.retain(|(k, _)| !k.starts_with("Content-T") && *k != "Content-Length");
        return Some(r)
    }
    r = r.header("Last-Modified", modified);
    let mut len = size;
    let mut offset = 0;
    if let Some(range) = req.header("range").and_then(|x|
        x.strip_prefix("bytes=")).and_then(|x| x.split_once('-')) {
        let start = if range.0.is_empty() {
            size.saturating_sub(range.1.parse().ok()?)
        } else { range.0.parse().ok()? };
        let end = range.1.parse::<u64>().ok().filter(|_|
            !range.0.is_empty()).unwrap_or(size - 1).min(size - 1);
        if start > end {
            return Some(reply(416, HTML,
                "<!doctype html>\n<html lang=en>\n<title>416 Requested Range Not Satisfiable</title>\n\
                    <h1>Requested Range Not Satisfiable</h1>\n<p>The server cannot provide the requested range.\
                    </p>\n").header("Content-Range",
                format!("bytes */{size}")))
        }
        len = end - start + 1;
        offset = start;
        r.status = 206;
        r = r.header("Accept-Ranges",
            "bytes").header("Content-Range",
            format!("bytes {start}-{end}/{size}"))
    }
    r.headers[1].1 = len.to_string();
    if offset != 0 { file.seek(SeekFrom::Start(offset)).ok()?; }
    r.body = Body::File(file, len);
    Some(r)
}

fn trip_files() -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir("trips")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|f| f.file_name().into_string().ok())
        .filter(|x| [".json", ".yaml", ".yml"].iter().any(|e| x.ends_with(e)))
        .collect();
    names.sort();
    names
}

struct Download {
    id: String,
    ics: String,
    json: String,
}

struct Web {
    password: String,
    provider: String,
    queue: sync::Queue,
    src: Mutex<Option<Source>>,
    lookups: Mutex<HashMap<String, V>>,
    results: Mutex<std::collections::VecDeque<Download>>,
    save: Mutex<()>,
    last: Mutex<V>,
    cache: Mutex<HashMap<String, live::Entry>>,
    tile: Mutex<Tile>,
    ready: std::sync::Condvar,
}

#[derive(Default)]
struct Tile {
    generation: u64,
    running: bool,
    value: Option<(Instant, V)>,
}

#[derive(Clone)]
struct App(Arc<Web>);

impl std::ops::Deref for App {
    type Target = Web;

    fn deref(&self) -> &Web { &self.0 }
}

impl App {
    fn new(provider: String, password: String) -> Self {
        let last = if provider == "demo" {
            None
        } else {
            fs::read(LAST).ok().and_then(|b| read_json(&b).ok()).filter(|v|
                v.at("wps").arr().len() >= 2 && v.at("result").dict())
        };
        App(Arc::new(Web {
            password,
            provider,
            queue: sync::Queue::default(),
            src: Mutex::new(None),
            lookups: Mutex::default(),
            results: Mutex::default(),
            save: Mutex::new(()),
            last: Mutex::new(last.unwrap_or(V::Null)),
            cache: Mutex::default(),
            tile: Mutex::default(),
            ready: Default::default(),
        }))
    }

    fn with_source<T>(
        &self,
        _turn: sync::Turn<'_>,
        deadline: Deadline,
        f: impl FnOnce(&mut Source) -> R<T>,
    ) -> R<T> {
        deadline.left()?;
        let mut s = lock(&self.src);
        if s.is_none() {
            *s = Some(Source::new(&self.provider, self.provider != "demo",
                false)?)
        }
        let src = s.as_mut().unwrap();
        src.deadline = deadline;
        src.client = None;
        let result = f(src);
        src.client = None;
        src.deadline.left()?;
        result
    }

    fn save_trip(&self, v: &V) -> R<V> {
        if !v.dict() { return Err(m!("need_json")) }
        let mut name = v.s("name").trim().to_string();
        if name.to_lowercase().ends_with(".yaml") || name.to_lowercase().ends_with(".yml") {
            name.truncate(name.rfind('.').unwrap())
        }
        if !valid_trip_name(&name) {
            return Err(m!("bad_name"))
        }
        let spec = Spec::parse(v, true)?;
        let path = format!("trips/{name}.yaml");
        let _save = lock(&self.save);
        if Path::new(&path).exists() && !v.at("overwrite").yes() {
            return Err(m!("exists", name = name))
        }
        fs::create_dir_all("trips")?;
        atomic(&path, &spec.dump())?;
        Ok(obj! {
            "saved": format!("{name}.yaml") })
    }

    fn plan(&self, v: &V, client: &http::BodyReader) -> R<V> {
        let s = Spec::parse(v, true)?;
        if s.dep.is_none() && s.arr.is_none() { return Err(m!("need_time")) }
        let client = client.client()?;
        let turn = self.queue.plan(|| client.disconnected())?;
        let (p, mut out) = self.with_source(turn, Deadline::plan(Instant::now()), |src| {
            src.client = Some(client);
            let before = src.count;
            let p = src.resolve_plan(&s)?;
            let mut plan = p.json();
            plan.set("alternatives",
                list(p.alt.iter().map(|a| {
                let mut alt =
                    Plan { trips: a.clone(), alt: vec![], ..p.clone() };
                alt.warnings = alt.validate();
                obj! {
                    "start": iso(alt.start()),
                    "end": iso(alt.end()),
                    "transfers": transfers(a),
                    "plan": alt.json()
                }
            })));
            let ok = p.complete && !p.s.stops.is_empty();
            let out = obj! {
                "plan": plan,
                "text": p.text(),
                "spec": p.s.form(),
                "costs": if
                    ok && v.at("costs").yes() { src.costs(&p)? } else { V::Null },
                "stay_options": if
                    ok && v.at("stay_options").yes() { src.options(&p)? } else { V::Null },
                "requests_used": src.count-before
            };
            Ok((p, out))
        })?;
        if out.compact().len() > 512*1024 { return Err(Msg::plain("Plan too large")) }
        let mut bytes = [0u8; 16];
        fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        bytes[6] = bytes[6] & 15 | 64;
        bytes[8] = bytes[8] & 63 | 128;
        let id = format!("{:032x}", u128::from_be_bytes(bytes));
        out.set("id", &id);
        let mut results = lock(&self.results);
        results.push_back(Download {
            id,
            ics: if p.trips.is_empty() { String::new() } else { p.ics() },
            json: json::render(&p.json(), Some("  ")),
        });
        if results.len() > 20 { results.pop_front(); }
        drop(results);
        if !p.trips.is_empty() {
            let mut last = lock(&self.last);
            *last = obj! {
                "wps": list(p.w.iter().map(Place::json)),
                "result": out.clone()
            };
            let mut tile = lock(&self.tile);
            tile.value = None;
            tile.generation += 1;
            drop(tile);
            if self.provider != "demo" {
                let _ = fs::create_dir_all(".cache");
                let _ = atomic(LAST, &json::render(&last, Some("")));
            }
        }
        Ok(out)
    }

    fn route(&self, r: &Request, reader: Option<&mut http::BodyReader>) -> R<Response> {
        let (url, query) = r.path.split_once('?').unwrap_or((&r.path, ""));
        let path = decode(url);
        let path = path.as_str();
        let public = matches!(path, "/launcher-status" | "/static/icon-32.png" | "/static/icon-256.png");
        let n = r.header("content-length").and_then(|s|
            s.trim().parse().ok()).unwrap_or(0usize);
        if n > if public { 4096 } else { 65536 } {
            return Ok(reply(413, HTML, "Request body too large"))
        }
        if !public && !self.password.is_empty() &&
            !auth(r.header("authorization").unwrap_or(""), &self.password) {
            std::thread::sleep(Duration::from_millis(500));
            return Ok(reply(401, HTML,
                "Login required").header("WWW-Authenticate",
                "Basic realm=\"Trip planner\", charset=\"UTF-8\""))
        }
        let (base, id) = path.rsplit_once('/').unwrap_or(("", ""));
        let allow = match path {
            "/api/plan" => "POST, OPTIONS",
            "/api/trips" => "GET, HEAD, POST, OPTIONS",
            "/" | "/result" | "/api/status" | "/api/places" | "/api/live"
            | "/api/last-result" | "/launcher-status" => "GET, HEAD, OPTIONS",
            _ if (path.starts_with("/static/") ||
                matches!(base, "/api/trips" | "/api/ics" | "/api/json")) &&
                !id.is_empty() => "GET, HEAD, OPTIONS",
            _ => return Ok(page(404)),
        };
        if r.command == "OPTIONS" {
            return Ok(reply(200, HTML, "").header("Allow", allow))
        }
        if !allow.split(", ").any(|x| x == r.command) {
            return Ok(page(405).header("Allow", allow))
        }
        if let Some(reader) = reader {
            return self.handle_post(r, reader, n, path);
        }
        let data = match path {
            "/api/status" => obj! {
                "demo": self.provider == "demo",
                "today": day(now()),
                "min_query": 3i64,
                "provider": &self.provider
            },
            "/api/places" => self.places(query, Deadline::lookup(r.arrived))?,
            "/api/trips" => obj! {
                "trips": list(trip_files().into_iter().map(val)) },
            "/api/live" => self.live(Deadline::lookup(r.arrived))?,
            "/api/last-result" => lock(&self.last).get("result").cloned().ok_or_else(||
                m!("plan_again"))?,
            "/launcher-status" => return Ok(self.launcher_reply(r)),
            _ if base == "/api/trips" => Self::saved_trip(id)?,
            _ if matches!(base, "/api/ics" | "/api/json") => return self.download(base, id),
            _ => return Ok(static_file(match path {
                "/" => "index.html",
                "/result" => "result.html",
                _ => &path[8..],
            }, r).unwrap_or_else(|| page(404))),
        };
        Ok(json_reply(data))
    }

    fn handle_post(&self, r: &Request, reader: &mut http::BodyReader, n: usize, path: &str) -> R<Response> {
        let Some(_budget) = Budget::reserve(n) else {
            return Ok(reply(503, HTML,
                "Busy").header("Retry-After", "1"))
        };
        let data = reader.read(n).map_err(|_| Msg::plain("Could not read request body"))?;
        if data.len() != n {
            return Err(Msg::plain("Incomplete request body"))
        }
        let typ = r.header("content-type").unwrap_or("").split(';').next().unwrap().trim().to_lowercase();
        if typ != "application/json" && !typ.ends_with("+json") {
            return Err(m!("need_json"))
        }
        let v = read_json(&data).map_err(|_| m!("need_json"))?;
        Ok(json_reply(if path == "/api/plan" {
            self.plan(&v, reader)?
        } else { self.save_trip(&v)? }))
    }

    fn places(&self, query: &str, deadline: Deadline) -> R<V> {
        let q = query.split('&')
            .filter_map(|p| p.split_once('='))
            .find(|(k, _)| decode(k) == "q")
            .map(|(_, v)| decode(&v.replace('+', " ")))
            .unwrap_or_default();
        let q = q.trim();
        let key = q.to_lowercase();
        if q.len() > 4096 { return Err(Msg::plain("Place query too long")) }
        if q.chars().count() < 3 {
            return Ok(obj! {
                "places": list([]) })
        }
        if let Some(v) = lock(&self.lookups).get(&key) { return Ok(v.clone()) }
        let start = Instant::now();
        let turn = self.queue.enter(deadline, Deadline::duration(10))?;
        let active = Deadline { end: deadline.end + start.elapsed() };
        self.with_source(turn, active, |s| {
            // Another request may have populated the cache while we waited.
            if let Some(v) = lock(&self.lookups).get(&key) { return Ok(v.clone()) }
            let out = obj! {
                "places": list(s.lookup(q, 6, true)?.iter().map(|(p, x)| obj! {
                    "name": &p.name,
                    "probability": py::round_n(*x, 2) }))
            };
            if out.compact().len() > 4096 { return Ok(out) }
            let mut cache = lock(&self.lookups);
            if cache.len() >= 256 { cache.clear() }
            cache.insert(key, out.clone());
            Ok(out)
        })
    }

    fn launcher_reply(&self, r: &Request) -> Response {
        let mut res = json_reply(self.launcher()).header("Vary", "Origin");
        if let Some(origin) = r.header("origin") && cors_allowed(&env("PLANNER_CORS_ORIGINS"), origin) {
            res = res.header("Access-Control-Allow-Origin", origin)
        }
        res
    }

    fn saved_trip(id: &str) -> R<V> {
        if !trip_files().iter().any(|x| x == id) {
            return Err(m!("trip_not_found"))
        }
        let mut s = Spec::load(&format!("trips/{id}")).map_err(|e|
            m!("trip_unreadable", name = id, detail = e.en))?;
        let t = now();
        s.date = s.date.max(day(t));
        if s.date == day(t) && s.dep.as_ref().is_some_and(|d| d < &hm(t)) {
            s.dep = Some(hm(t))
        }
        Ok(s.form())
    }

    fn download(&self, base: &str, id: &str) -> R<Response> {
        let results = lock(&self.results);
        let item = results.iter().find(|x| x.id == id);
        let ics = base == "/api/ics";
        let item = item.filter(|x| !ics || !x.ics.is_empty()).ok_or_else(||
            m!(if ics { "no_ics" } else { "plan_again" }))?;
        Ok(if ics {
            reply(200, "text/calendar; charset=utf-8",
                item.ics.clone()).header("Content-Disposition",
                "attachment; filename=\"trip.ics\"")
        } else {
            reply(200, "application/json",
                item.json.clone()).header("Content-Disposition",
                "attachment; filename=\"trip.json\"")
        })
    }
}

use std::sync::atomic::{AtomicUsize, Ordering};

static USED: AtomicUsize = AtomicUsize::new(0);
struct Budget(usize);

impl Budget {
    fn reserve(n: usize) -> Option<Self> {
        let n = n.max(4096);
        USED.try_update(Ordering::SeqCst, Ordering::SeqCst,
            |x| (x + n <= 512 * 1024).then_some(x + n)).ok().map(|_| Self(n))
    }
}

impl Drop for Budget {
    fn drop(&mut self) { USED.fetch_sub(self.0, Ordering::SeqCst); }
}

impl http::Handler for App {
    fn get(&self, r: &Request) -> Reply {
        Reply::Send(self.route(r, None).unwrap_or_else(error))
    }

    fn post(&self, r: &Request, b: &mut http::BodyReader) -> Reply {
        Reply::Send(self.route(r, Some(b)).unwrap_or_else(error))
    }
}

pub(crate) fn web(args: Vec<String>) {
    let mut host = std::env::var("PLANNER_HOST").unwrap_or("127.0.0.1".into());
    let mut port = 8765;
    let mut mode = provider();
    let mut demo = false;
    let mut it = args.into_iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--demo" => demo = true,
            "--host" => host = it.next().unwrap_or_default(),
            "--port" => port = it.next().and_then(|x|
                x.parse::<u16>().ok()).unwrap_or_else(|| wrong("", "invalid port")),
            "--provider" => mode = it.next().unwrap_or_default(),
            "-h" | "--help" => {
                println!("planner web [--demo] [--host HOST] [--port PORT] [--provider ojp|motis|auto]");
                return
            }
            _ => wrong("", "unknown web option"),
        }
    }
    if !matches!(mode.as_str(), "auto" | "ojp" | "motis") {
        wrong("", "invalid provider")
    }
    if demo { mode = "demo".into() }
    let password = env("PLANNER_WEB_PASSWORD");
    let local = matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1");
    if !local && password.is_empty() && env("PLANNER_ALLOW_NO_PASSWORD") != "1" {
        eprintln!(
            "Refusing to listen on {host} without a password: set PLANNER_WEB_PASSWORD (or \
            PLANNER_ALLOW_NO_PASSWORD=1 if the network is private anyway).");
        std::process::exit(1)
    }
    check_storage();
    cleanup_temps();
    let app = Arc::new(App::new(mode.clone(), password.clone()));

    println!("Trip planner web UI ({})", if
        demo { "DEMO mode, invented timetable".into() } else { format!("live mode, provider {mode}") });
    println!("Open http://{}:{port}  (Ctrl+C to stop){}", if local { "127.0.0.1" } else { &host }, if
        password.is_empty() { "" } else { "  [password required]" });
    let listener = std::net::TcpListener::bind((host.as_str(),
        port)).unwrap_or_else(|e| { eprintln!("Cannot listen: {e}"); std::process::exit(1) });
    http::serve(listener, app, http::Limits::default())
}

#[path = "live.rs"]
mod live;

