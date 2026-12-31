use crate::{Msg, R, V, json, read_json};
use crate::service::Source;
use std::io::{Read, Write};
use std::{
    io::{self, BufRead, BufReader},
    time::{Duration, Instant},
    net::TcpStream,
};

// One absolute deadline includes all provider calls, retries and throttling.
#[derive(Clone, Copy)]
pub(crate) struct Deadline {
    pub(crate) end: Instant,
}

pub(crate) fn timeout() -> Msg { m!("request_timeout") }

impl Deadline {
    pub(crate) fn duration(seconds: u64) -> Duration { transport::duration(seconds) }
    pub(crate) fn lookup(start: Instant) -> Self { Self { end: start + Self::duration(60) } }
    pub(crate) fn plan(start: Instant) -> Self { Self { end: start + Self::duration(600) } }
    pub(crate) fn left(self) -> R<Duration> {
        self.end.checked_duration_since(tick()).filter(|d| !d.is_zero()).ok_or_else(timeout)
    }

    pub(crate) fn sleep(self, duration: Duration) -> R<()> {
        pause(self.left()?.min(duration));
        self.left().map(|_| ())
    }
}

mod transport {
    use super::*;
    use std::net::ToSocketAddrs;
    use crate::sync;
    use std::sync::{Arc, OnceLock};

    pub(super) use std::thread::sleep as pause;

    pub(crate) fn tick() -> Instant { Instant::now() }
    pub(super) fn duration(seconds: u64) -> Duration { Duration::from_secs(seconds) }
    pub(super) fn throttled() -> bool { true }
    pub(super) fn backoff(src: &Source, wait: u64) -> R<()> {
        let end = tick() + duration(wait);
        while let Some(left) = end.checked_duration_since(tick()) {
            src.check_client()?;
            src.deadline.sleep(left.min(Duration::from_millis(250)))?;
        }
        Ok(())
    }
    // Standard-library DNS resolution has no timeout. Bound both the caller's
    // wait and the total number of outstanding resolver jobs.
    fn addresses(host: &'static str, end: Instant) -> io::Result<Vec<std::net::SocketAddr>> {
        static RESOLVERS: OnceLock<Arc<sync::Slots>> = OnceLock::new();
        let slot = RESOLVERS.get_or_init(|| sync::Slots::new(2))
            .try_take().ok_or(io::ErrorKind::WouldBlock)?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        std::thread::Builder::new().spawn(move || {
            let _slot = slot;
            let _ = tx.send((host, 443).to_socket_addrs().map(Iterator::collect));
        })?;
        rx.recv_timeout(end.saturating_duration_since(Instant::now()))
            .map_err(|_| io::ErrorKind::TimedOut)?
    }

    fn tls_config() -> Option<Arc<rustls::ClientConfig>> {
        static CONFIG: OnceLock<Option<Arc<rustls::ClientConfig>>> = OnceLock::new();
        CONFIG.get_or_init(|| {
            let mut roots = rustls::RootCertStore::empty();
            let found = rustls_native_certs::load_native_certs();
            for cert in found.certs { let _ = roots.add(cert); }
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let config = rustls::ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions().ok()?
                .with_root_certificates(roots)
                .with_no_client_auth();
            Some(Arc::new(config))
        }).clone()
    }

    fn tls_request(tcp: Timed, host: &'static str, req: &str) -> io::Result<Answer> {
        let name = host.try_into().map_err(|_| invalid())?;
        let config = tls_config().ok_or_else(invalid)?;
        let conn = rustls::ClientConnection::new(config, name).map_err(|_| invalid())?;
        let mut wire = rustls::StreamOwned::new(conn, tcp);
        wire.write_all(req.as_bytes())?;
        response(wire)
    }

    pub(super) fn exchange(motis: bool, req: &str, deadline: Instant, step: Duration) -> io::Result<Answer> {
        let host = if motis { "api.transitous.org" } else { "api.opentransportdata.swiss" };
        for addr in addresses(host, deadline)? {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else { break };
            if let Ok(tcp) = TcpStream::connect_timeout(&addr, step.min(left)) {
                return tls_request(Timed(tcp, deadline, step), host, req);
            }
        }
        Err(io::ErrorKind::ConnectionRefused.into())
    }
}

pub(crate) use transport::tick;
use transport::{pause, exchange};

const MAX_REPLY: usize = 4 * 1024 * 1024;
pub(crate) const MAX_NODES: u32 = 240_000;

fn oversized() -> io::Error { io::ErrorKind::FileTooLarge.into() }

fn inflate_error(error: miniz_oxide::inflate::DecompressError) -> io::Error {
    if error.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput { oversized() } else { invalid() }
}

// Limit every underlying socket operation, including reads by the TLS handshake.
struct Timed(TcpStream, Instant, Duration);

impl Timed {
    fn left(&self) -> io::Result<Duration> {
        self.1.checked_duration_since(Instant::now()).map(|x| x.min(self.2)).filter(|x|
            !x.is_zero()).ok_or(io::ErrorKind::TimedOut.into())
    }
}

impl Read for Timed {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.0.set_read_timeout(Some(self.left()?))?;
        self.0.read(b)
    }
}

impl Write for Timed {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.set_write_timeout(Some(self.left()?))?;
        self.0.write(b)
    }

    fn flush(&mut self) -> io::Result<()> { self.0.flush() }
}

pub(crate) struct Answer {
    pub(crate) code: u16,
    pub(crate) retry: Option<u64>,
    pub(crate) data: Vec<u8>,
}

fn invalid() -> io::Error { io::ErrorKind::InvalidData.into() }
pub(crate) fn response(stream: impl Read) -> io::Result<Answer> {
    let mut input = stream.take((MAX_REPLY + 65536) as u64);
    let response = read_response(&mut input);
    if input.limit() == 0 && response.is_err() { return Err(oversized()) }
    response
}

fn read_response(stream: impl Read) -> io::Result<Answer> {
    let mut r = BufReader::new(stream);

    fn line(r: &mut impl BufRead) -> io::Result<String> {
        let mut s = String::new();
        r.take(8192).read_line(&mut s)?;
        if !s.ends_with('\n') { return Err(invalid()) }
        Ok(s.trim().into())
    }
    let code = line(&mut r)?.split_whitespace().nth(1).and_then(|x|
        x.parse().ok()).ok_or_else(invalid)?;
    let (mut len, mut chunked, mut retry, mut encoding) = (None, false, None, String::new());
    loop {
        let s = line(&mut r)?;
        if s.is_empty() { break }
        if let Some((k, v)) = s.split_once(':') {
            let v = v.trim();
            match k.to_ascii_lowercase().as_str() {
                "content-length" => len = Some(v.parse::<usize>().map_err(|_| invalid())?),
                "retry-after" if !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()) =>
                    retry = Some(v.parse::<u64>().unwrap_or(30).min(30)),
                "transfer-encoding" => chunked = v.eq_ignore_ascii_case("chunked"),
                "content-encoding" => encoding = v.to_lowercase(),
                _ => (),
            }
        }
    }
    let mut data = vec![];
    if chunked {
        loop {
            let n = usize::from_str_radix(line(&mut r)?.split(';').next().unwrap(),
                16).map_err(|_| invalid())?;
            if n == 0 { break }
            let i = data.len();
            if n > MAX_REPLY - i { return Err(oversized()) }
            data.resize(i + n, 0);
            r.read_exact(&mut data[i..])?;
            if !line(&mut r)?.is_empty() { return Err(invalid()) }
        }
    } else if let Some(n) = len {
        if n > MAX_REPLY { return Err(oversized()) }
        data.resize(n, 0);
        r.read_exact(&mut data)?
    } else {
        r.take(MAX_REPLY as u64 + 1).read_to_end(&mut data)?;
        if data.len() > MAX_REPLY { return Err(oversized()) }
    }

    use miniz_oxide::inflate::*;

    if encoding == "gzip" {
        if data.len() < 18 || data[..3] != [31, 139, 8] {
            return Err(invalid())
        }
        let f = data[3];
        let mut i = 10;
        if f & 4 != 0 {
            i += 2 + u16::from_le_bytes([data[10], data[11]]) as usize
        }
        for flag in [8, 16] {
            if f & flag != 0 {
                i += data.get(i..).and_then(|b|
                    b.iter().position(|x| *x == 0)).ok_or_else(invalid)? + 1
            }
        }
        if f & 2 != 0 { i += 2 }
        data = decompress_to_vec_with_limit(data.get(i..data.len() -
            8).ok_or_else(invalid)?, MAX_REPLY).map_err(inflate_error)?
    } else if encoding == "deflate" {
        data = match decompress_to_vec_zlib_with_limit(&data, MAX_REPLY) {
            Err(e) if e.status != TINFLStatus::HasMoreOutput =>
                decompress_to_vec_with_limit(&data, MAX_REPLY),
            other => other,
        }.map_err(inflate_error)?
    }
    Ok(Answer { code, retry, data })
}

pub(crate) struct Bucket {
    burst: f64,
    tokens: f64,
    rate: f64,
    pub(crate) last: Instant,
}

impl Bucket {
    pub(crate) fn new(burst: f64, rate: f64) -> Self {
        Self { burst, tokens: burst, rate: rate / 60., last: Instant::now() }
    }

    pub(crate) fn wait(&mut self, at: Instant) -> f64 {
        self.tokens = (self.tokens +
            (at - self.last).as_secs_f64() * self.rate).min(self.burst);
        self.last = at;
        if self.tokens >= 1. {
            self.tokens -= 1.;
            0.
        } else { (1. - self.tokens) / self.rate }
    }

    fn acquire(&mut self, deadline: Deadline) -> R<()> {
        if !transport::throttled() { return Ok(()) }
        loop {
            let s = self.wait(tick());
            if s == 0. { return Ok(()) }
            deadline.sleep(Duration::from_secs_f64(s).max(Duration::from_nanos(1)))?;
        }
    }
}

pub(crate) fn encode(s: &str) -> String {
    s.bytes().map(|c| match c {
        b' ' => "+".into(),
        b'-' | b'.' | b'_' | b'~' => (c as char).to_string(),
        _ if c.is_ascii_alphanumeric() => (c as char).to_string(),
        _ => format!("%{c:02X}"),
    }).collect()
}

impl Source {
    pub(crate) fn post(&mut self, body: String) -> R<String> {
        self.send("/ojp20", Some(body))
    }

    pub(crate) fn get(&mut self, path: &str) -> R<V> {
        let s = self.send(path, None)?;
        match json::loads_text(s.as_bytes(), 48, MAX_NODES) {
            Ok(v) => Ok(v),
            Err(json::Error::TooLarge) => Err(m!("answer_too_large")),
            Err(json::Error::TooDeep) => Err(Msg::plain("JSON nesting too deep")),
            _ => Err(m!("bad_json_motis")),
        }
    }

    fn request(&self, path: &str, body: Option<String>) -> String {
        if let Some(b) = body {
            format!(
                "POST {path} HTTP/1.1\r\nHost: api.opentransportdata.swiss\r\nUser-Agent: \
                multi-stop-trip-planner/0.1\r\nAccept-Encoding: gzip, deflate\r\nAccept: */*\r\nConnection: \
                keep-alive\r\nAuthorization: Bearer {}\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\
                \r\n{b}", self.key, b.len())
        } else {
            format!(
                "GET {path} HTTP/1.1\r\nHost: api.transitous.org\r\nUser-Agent: multi-stop-trip-planner/0.1 \
                ({})\r\nAccept-Encoding: gzip, deflate\r\nAccept: application/json\r\nConnection: keep-alive\r\n\
                \r\n", self.contact)
        }
    }

    fn attempt(&mut self, path: &str, motis: bool, req: &str) -> R<io::Result<Answer>> {
        self.deadline.left()?;
        self.check_client()?;
        if path.starts_with("/api/v6/") { self.spend()? }
        self.buckets[motis as usize].acquire(self.deadline)?;
        self.deadline.left()?;
        self.check_client()?;
        let step = Duration::from_secs(if motis { 60 } else { 30 });
        let attempt = tick() + Deadline::duration(if motis { 120 } else { 60 });
        let end = self.deadline.end.min(attempt);
        self.count += 1;
        // Consume a completed answer even if the phone disconnected. Only
        // cancel before another call or retry, so the last result can be saved.
        let result = exchange(motis, req, end, step);
        if tick() >= end {
            self.deadline.end = end;
            return Err(timeout());
        }
        Ok(result)
    }

    fn send(&mut self, path: &str, body: Option<String>) -> R<String> {
        let motis = body.is_none();
        let req = self.request(path, body);
        for i in 0..4 {
            let mut wait = 1 << i;
            match self.attempt(path, motis, &req)? {
                Err(e) if e.kind() == io::ErrorKind::FileTooLarge => return Err(m!("answer_too_large")),
                Err(e) if i == 3 => {
                    let kind = match e.kind() {
                        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => "ReadTimeout",
                        _ => "ConnectionError",
                    };
                    return Err(m!(if motis { "net_motis" } else { "net_ojp" }, kind = kind));
                }
                Err(_) => (),
                Ok(Answer { code: 200, data, .. }) => {
                    return String::from_utf8(data).map_err(|_| Msg::plain("Invalid UTF-8 from provider"));
                }
                Ok(Answer { code: code @ (429 | 500..), retry, .. }) => {
                    if i == 3 {
                        return Err(m!(if motis { "busy_motis" } else { "busy_ojp" }, code = code));
                    }
                    wait = retry.unwrap_or(wait);
                }
                Ok(Answer { code, data, .. }) => return Err(provider_error(motis, code, &data)),
            }
            self.check_client()?;
            transport::backoff(self, wait)?;
        }
        unreachable!()
    }
}

fn provider_error(motis: bool, code: u16, data: &[u8]) -> Msg {
    if motis {
        let detail = read_json(data).ok().map(|v| v.first(&["error"])).unwrap_or_default();
        let key = if detail.is_empty() { "http_motis" } else { "http_motis_msg" };
        return m!(key, code = code, detail = detail);
    }
    if matches!(code, 401 | 403) {
        return m!("auth_rejected", code = code);
    }
    let b = &data[..data.len().min(200)];
    let quote = if b.contains(&39) && !b.contains(&34) {
        '"'
    } else { '\'' };
    let mut body = format!("b{quote}");
    for &c in b {
        body.push_str(&match c {
            10 => "\\n".into(),
            13 => "\\r".into(),
            9 => "\\t".into(),
            32..=126 if c as char == quote || c == 92 => format!("\\{}", c as char),
            32..=126 => (c as char).to_string(),
            _ => format!("\\x{c:02x}"),
        })
    }
    body.push(quote);
    m!("unexpected_ojp", code = code, body = body)
}
