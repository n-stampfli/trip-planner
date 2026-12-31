use crate::{Msg, R, V, json, read_json};
use crate::{network::*, demo::*, ojp::*, time::*, planner::*};
use std::{fs, path::Path, io::{self, Write}, time::{Instant, Duration}};

const CACHE: &str = ".cache/places.json";
const USAGE: &str = ".cache/transitous_usage.json";

pub(crate) fn valid_trip_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 60 && name.chars().enumerate().all(|(i, c)| {
        c.is_ascii_alphanumeric() || "ÄÖÜäöüéèà".contains(c) || i > 0 && " _-".contains(c)
    })
}

// Match only paths atomic() can produce, including canonical decimal numbers.
fn temp_writer(dir: &str, name: &str) -> Option<u32> {
    let (stem, seq) = name.strip_suffix(".tmp")?.rsplit_once('.')?;
    let (base, pid) = stem.rsplit_once('.')?;
    let writer = pid.parse::<u32>().ok()?;
    if writer == 0 || writer.to_string() != pid || seq.parse::<u64>().ok()?.to_string() != seq {
        return None;
    }
    let ours = match dir {
        "trips" => base.strip_suffix(".yaml").is_some_and(valid_trip_name),
        ".cache" => matches!(base, "places.json" | "last_plan.json" | "transitous_usage.json"),
        _ => false,
    };
    ours.then_some(writer)
}

pub(crate) fn cleanup_temps() {
    use std::os::unix::fs::MetadataExt;

    let Ok(me) = fs::metadata("/proc/self") else { return };
    for dir in ["trips", ".cache"] {
        if !fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) { continue }
        let Ok(entries) = fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(|s| temp_writer(dir, s)) else { continue };
            // Own PID can recur after a container restart. Cleanup runs before
            // we start any writers. Treat an inaccessible PID as still active.
            if pid != std::process::id() &&
                Path::new(&format!("/proc/{pid}")).try_exists().unwrap_or(true) {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else { continue };
            if !meta.is_file() || meta.uid() != me.uid() || meta.nlink() != 1 { continue }
            let Ok(file) = fs::File::open(&path) else { continue };
            if file.try_lock().is_err() { continue }
            if fs::symlink_metadata(&path).is_ok_and(|m| m.dev() == meta.dev() && m.ino() == meta.ino()) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

pub(crate) fn atomic(path: &str, s: &str) -> R<()> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp =
        format!("{path}.{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let mut file = fs::File::create_new(&tmp)?;
    file.try_lock().map_err(Msg::plain)?;
    let result = file.write_all(s.as_bytes()).and_then(|_|
        file.sync_all()).and_then(|_| fs::rename(&tmp, path));
    if result.is_err() { let _ = fs::remove_file(tmp); }
    Ok(result?)
}

// Probe the mounted directories as the runtime user. Never truncate an existing file.
pub(crate) fn check_storage() {
    for dir in [".", "trips", ".cache"] {
        let path = Path::new(dir);
        if dir != "." && !path.exists() { continue }
        let probe = path.join(format!(".planner-write-check-{}", std::process::id()));
        if let Err(e) = fs::File::create_new(&probe).and_then(|_| fs::remove_file(&probe)) {
            eprintln!("Warning: data folder {dir} is not writable: {e}");
        }
    }
}

// Lock a stable sibling inode across the entire read-modify-rename operation.
fn file_lock(path: &str, deadline: Deadline) -> R<fs::File> {
    fs::create_dir_all(".cache")?;
    let lock = fs::OpenOptions::new().create(true).append(true).open(format!("{path}.lock"))?;
    loop {
        deadline.left()?;
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(fs::TryLockError::WouldBlock) => deadline.sleep(Duration::from_millis(5))?,
            Err(fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}

fn stored(path: &str) -> V {
    fs::read(path).ok().and_then(|s| read_json(&s).ok()).filter(V::dict).unwrap_or(obj! {})
}

#[derive(Default)]
struct Usage {
    date: String,
    persisted: i64,
    pending: i64,
}

impl Source {
    pub(crate) fn spend(&mut self) -> R<()> {
        let lock = match file_lock(USAGE, self.deadline) {
            Ok(lock) => Some(lock),
            Err(e) if !e.code.is_empty() => return Err(e),
            Err(_) => None,
        };
        self.deadline.left()?;
        let date = &utc(now())[..10];
        let usage = &mut self.usage;
        if usage.date != date {
            *usage = Usage { date: date.into(), ..Usage::default() };
        }
        // Include other writers' charges and keep our unsaved charges separate
        // until a locked atomic write succeeds.
        let saved = stored(USAGE);
        if saved.s("date") == date {
            usage.persisted = usage.persisted.max(saved.at("count").num().unwrap_or(0));
        }
        let count = usage.persisted.saturating_add(usage.pending);
        if count >= self.limit {
            return Err(m!("daily_limit", count = count, limit = self.limit))
        }
        usage.pending += 1;
        if lock.is_some() {
            let text = json::dumps(&obj! { "date": date, "count": count + 1 }).unwrap();
            if atomic(USAGE, &text).is_ok() {
                usage.persisted = count + 1;
                usage.pending = 0;
            }
        }
        if usage.pending == 1 {
            eprintln!("Warning: MOTIS counter is not writable. Counting requests in memory.");
        }
        Ok(())
    }
}

fn coord(s: &str) -> Option<f64> {
    let s = s.trim();
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.starts_with('.') || digits.ends_with('.') ||
        !digits.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None
    }
    s.parse().ok()
}

impl Place {
    pub(crate) fn json(&self) -> V {
        obj! {
            "name": &self.name,
            "ref": (!self.id.is_empty()).then_some(&self.id),
            "lat": self.lat,
            "lon": self.lon,
            "source": (!self.source.is_empty()).then_some(&self.source)
        }
    }

    pub(crate) fn from(v: &V) -> Self {
        Self {
            name: v.s("name"),
            id: v.first(&["ref"]),
            lat: v.at("lat").float(),
            lon: v.at("lon").float(),
            source: v.first(&["source"]),
        }
    }
}

pub(crate) struct Source {
    pub(crate) deadline: Deadline,
    pub(crate) client: Option<crate::http::Client>,
    pub(crate) provider: String,
    pub(crate) key: String,
    pub(crate) contact: String,
    limit: i64,
    usage: Usage,
    pub(crate) count: usize,
    pub(crate) buckets: [Bucket; 2],
    cache: bool,
    interactive: bool,
}

fn config(k: &str) -> String {
    let x = std::env::var(k).ok().or_else(|| {
        fs::read_to_string(".env").ok()?.lines().find_map(|line| {
            let (a, b) = line.split_once('=')?;
            (a.trim() ==
                k).then(|| b.split(" #").next().unwrap().to_owned())
        })
    }).unwrap_or_default();
    x.trim().trim_matches(['\'', '"']).to_owned()
}

impl Source {
    pub(crate) fn new(mut provider: &str, cache: bool, interactive: bool) -> R<Self> {
        let demo = provider == "demo";
        let config = |name| if demo { String::new() } else { config(name) };
        let key = config("OJP_API_KEY");

        let contact = config("TRANSITOUS_CONTACT");
        if provider == "ojp" && key.is_empty() {
            return Err(m!("key_missing"))
        }
        if provider == "auto" && key.is_empty() {
            eprintln!("Note: no OJP key in .env, so only Transitous is used.");
            provider = "motis"
        }
        if matches!(provider, "auto" | "motis") && contact.is_empty() {
            return Err(m!("contact_missing"))
        }
        if key.contains(['\r', '\n']) || contact.contains(['\r', '\n']) {
            return Err(Msg::plain("Invalid configuration"))
        }
        Ok(Self {
            client: None,
            deadline: Deadline::lookup(Instant::now()),
            provider: provider.into(),
            key,
            contact,
            limit: config("TRANSITOUS_DAILY_LIMIT").parse().unwrap_or(720),
            count: 0,
            usage: Usage::default(),
            buckets: [Bucket::new(5., 40.), Bucket::new(3., 30.)],
            cache,
            interactive,
        })
    }

    pub(crate) fn check_client(&self) -> R<()> {
        if self.client.as_ref().is_some_and(|c| c.disconnected()) {
            return Err(Msg::plain("Client disconnected"))
        }
        Ok(())
    }

    pub(crate) fn resolve(&mut self, q: &str) -> R<Place> {
        if let Some((a, b)) = q.split_once(',') && let (Some(lat), Some(lon)) = (coord(a), coord(b)) {
            return Ok(Place {
                name: format!("{lat:.5},{lon:.5}"),
                lat: Some(lat),
                lon: Some(lon),
                    ..Default::default()
            })
        }
        let key = q.trim().to_lowercase();
        if self.cache && let Ok(b) = fs::read(CACHE) &&
            let Ok(v) = read_json(&b) && v.at(&key).at("name").yes() {
            return Ok(Place::from(v.at(&key)))
        }
        let mut found = self.lookup(q, 5, true)?;
        if found.is_empty() { found = self.lookup(q, 5, false)? }
        if found.is_empty() { return Err(m!("place_not_found", text = q)) }
        let i = if let Some(i) = found.iter().position(|(p, _)| p.name.to_lowercase() == key) {
            i
        } else if self.interactive && found.len() > 1 {
            println!("\"{q}\" is ambiguous. Pick one:");
            for (i, (p, _)) in found.iter().enumerate() {
                println!("  {}) {}  [{}]", i+1, p.name, p.source)
            }
            print!("Number (Enter = 1): ");
            io::stdout().flush()?;
            let mut line = String::new();
            let start = tick();
            io::stdin().read_line(&mut line)?;
            self.deadline.end += tick() - start;
            line.trim().parse::<usize>().ok().filter(|i|
                *i > 0 && *i <= found.len()).unwrap_or(1) - 1
        } else { 0 };
        let p = found.remove(i).0;
        if self.cache {
            let _lock = file_lock(CACHE, self.deadline)?;
            let mut v = stored(CACHE);
            v.set(&key, p.json());
            atomic(CACHE, &json::render(&v, Some(" ")))?
        }
        Ok(p)
    }

    pub(crate) fn lookup(&mut self, q: &str, n: i64, stops: bool) -> R<Vec<(Place, f64)>> {
        self.deadline.left()?;
        self.check_client()?;
        if self.provider == "demo" { return Ok(demo_lookup(q, n)) }
        if self.provider == "ojp" { return self.ojp_lookup(q, n, stops) }
        let mut out = vec![];
        if self.provider == "auto" {
            let outer = self.deadline;
            self.deadline = Deadline {
                end: outer.end.min(tick() + Deadline::duration(20)),
            };
            let result = self.ojp_lookup(q, n, stops);
            self.deadline = outer;
            self.deadline.left()?;
            match result {
                Ok(v) => out = v,
                Err(e) if e.code == "auth_rejected" => return Err(e),
                _ => (),
            }
            if out.iter().any(|(p, _)| p.name.to_lowercase() == q.trim().to_lowercase()) {
                return Ok(out)
            }
        }
        out.extend(self.m_lookup(q, n, stops)?);
        Ok(out)
    }

    pub(crate) fn trips(&mut self, a: &Place, b: &Place, t: i64, back: bool, n: usize,
        max: Option<i64>) -> R<Vec<Trip>> {
        self.deadline.left()?;
        self.check_client()?;
        if self.provider == "demo" {
            self.count += 1;
            return Ok(demo_trips(&a.name, &b.name, t, back, n, max))
        }
        if self.provider == "motis" || self.provider == "auto" &&
            (a.source != "ojp" || b.source != "ojp") {
            return self.m_trips(a, b, t, back, n, max)
        }
        let time = format!("<DepArrTime>{}</DepArrTime>", utc(t));
        let limit = max.map(|x|
            format!("<TransferLimit>{x}</TransferLimit>")).unwrap_or_default();
        ojp_trips(&self.post(envelope("Trip", "TR",
            format!(
                "<Origin>{}{}</Origin><Destination>{}{}</Destination><Params><NumberOfResults>{n}\
                </NumberOfResults>{limit}<IncludeIntermediateStops>false</IncludeIntermediateStops>\
                <UseRealtimeData>full</UseRealtimeData></Params>", reference(a), if
            back { "" } else { &time }, reference(b), if back { &time } else { "" })))?)
    }
}
