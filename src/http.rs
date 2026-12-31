//! Bounded, single-request HTTP connections.
use crate::py;
use std::collections::VecDeque;
use crate::sync::{Slot, Slots};
use crate::webdate;
use socket2::SockRef;
use std::fs::File;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_LINE: usize = 65536;
const MAX_HEADER_LINES: usize = 100;
const MAX_HEADER_BYTES: usize = 128 * 1024;

/// The buffers asked of the kernel for each connection (Linux gives twice this).
const SEND_BUFFER: usize = 32 * 1024;
const RECEIVE_BUFFER: usize = 32 * 1024;
const POLL: Duration = Duration::from_millis(200);

/// The most that is read and thrown away of what a client still sends when the answer is out.
const DRAIN: usize = 4 << 20;
pub const THREAD_STACK: usize = 4 << 20;

#[derive(Clone, Copy)]
pub struct Limits {
    /// Time for the request line and all headers together.
    pub head: Duration,
    /// Time for the whole body.
    pub body: Duration,
    /// Time for one write of the answer to make progress.
    pub write: Duration,
    /// Time for the whole answer.
    pub answer: Duration,
    /// Concurrent active workers. Incomplete heads are counted separately.
    pub connections: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            head: Duration::from_secs(10),
            body: Duration::from_secs(30),
            write: Duration::from_secs(30),
            answer: Duration::from_secs(120),
            connections: 80,
        }
    }
}

pub enum Body {
    Bytes(Vec<u8>),
    /// An open file and the number of bytes to send of it.
    File(File, u64),
}

pub struct Response {
    pub status: u16,
    /// After Server and Date, in this order.
    pub headers: Vec<(&'static str, String)>,
    pub body: Body,
}

pub struct Request {
    pub arrived: Instant,
    pub command: String,
    /// The target as Python holds it in self.path (a leading "//" reduced to "/").
    pub path: String,
    /// Names in lower case, values as Python's email parser gives them.
    pub headers: Vec<(String, String)>,
}

impl Request {
    /// headers.get(): the first one with this name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|h| h.0 == name).map(|h| h.1.as_str())
    }
}

/// What a handler decides.
pub enum Reply {
    Send(Response),
}

pub enum BodyError {
    /// The client was too slow.
    Slow,
    /// The connection broke.
    Gone,
}

/// The body of a request, read when the handler asks for it.
pub struct BodyReader<'a> {
    reader: &'a mut Reader,
    limit: Duration,
}

pub(crate) enum Client {
    Tcp(TcpStream),
}

impl Client {
    // Only called after the body was read, while this worker owns the socket.
    // Peek without consuming bytes or blocking the provider queue.
    pub fn disconnected(&self) -> bool {
        let Self::Tcp(stream) = self;
        if stream.set_nonblocking(true).is_err() { return true }
        let result = stream.peek(&mut [0u8; 1]);
        if stream.set_nonblocking(false).is_err() { return true }
        match result {
            Ok(n) => n == 0,
            Err(e) => !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted),
        }
    }
}

impl BodyReader<'_> {
    pub(crate) fn client(&self) -> std::io::Result<Client> {
        let stream = &self.reader.stream;
        stream.try_clone().map(Client::Tcp)
    }

    /// rfile.read(n): n bytes, or fewer if the client closes first.
    pub fn read(&mut self, n: usize) -> Result<Vec<u8>, BodyError> {
        self.reader.deadline = Instant::now() + self.limit;
        self.reader.exactly(n).map_err(|e| match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => BodyError::Slow,
            _ => BodyError::Gone,
        })
    }
}

pub trait Handler: Send + Sync {
    fn get(&self, request: &Request) -> Reply;

    fn post(&self, request: &Request, body: &mut BodyReader) -> Reply;
}

struct Server {
    app: Arc<dyn Handler>,
    limits: Limits,
}

/// Block on the first accept only when no connected client needs polling.
fn accept_batch(empty: bool, mut accept: impl FnMut(bool) -> bool) -> usize {
    let mut count = 0;
    while count < 64 && accept(!empty || count > 0) { count += 1; }
    count
}

/// Serves until the process ends.
pub fn serve(listener: TcpListener, app: Arc<dyn Handler>, limits: Limits) {
    // A panic message could quote a value: print only where it happened.
    std::panic::set_hook(Box::new(|info| {
        let place = info.location().map_or_else(String::new, |l| format!(" in {}:{}", l.file(), l.line()));
        eprintln!("internal error{place}");
    }));
    let connections = Slots::new(limits.connections);
    let socket = SockRef::from(&listener);
    if socket.set_send_buffer_size(SEND_BUFFER).and_then(|()| socket.set_recv_buffer_size(RECEIVE_BUFFER))
        .is_err() {
        eprintln!("cannot set the buffer sizes of connections");
    }
    let server = Arc::new(Server { app, limits });
    let mut idle = VecDeque::new();
    let mut polling = false;
    loop {
        // Bound each accept batch so a continuous stream of new clients
        // cannot starve an already connected client finishing its headers.
        let accepted = accept_batch(idle.is_empty(), |nonblocking| {
            if polling != nonblocking {
                if listener.set_nonblocking(nonblocking).is_err() {
                    eprintln!("cannot change listener mode");
                    return false;
                }
                polling = nonblocking;
            }
            match listener.accept() {
                Ok((stream, _)) => {
                    if stream.set_nonblocking(true).is_ok() {
                        idle.push_back(Pending::new(stream, Instant::now()));
                    }
                    true
                }
                Err(e) => {
                    if matches!(e.raw_os_error(), Some(23 | 24)) {
                        idle.pop_front();
                    }
                    false
                }
            }
        });
        poll_heads(&mut idle, limits.head, |mut pending| {
            let Some(slot) = connections.try_take() else {
                // All active workers are busy. Never block the acceptor.
                let _ = pending.stream
                    .write(
                    b"HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\nRetry-After: 1\r\nContent-Length: \
                    0\r\n\r\n");
                return;
            };
            let server = server.clone();
            let thread = std::thread::Builder::new().stack_size(THREAD_STACK).spawn(move || {
                let _slot: Slot = slot;
                let _ = handle(&server, pending);
            });
            if thread.is_err() {
                eprintln!("cannot start a thread");
            }
        });
        if accepted < 64 && (!idle.is_empty() || accepted == 0) {
            std::thread::sleep(Duration::from_millis(8));
        }
    }
}

// No per-connection thread or preallocated read buffer until a complete

// header block is present. Keep any bytes following it for BodyReader.
const MAX_IDLE: usize = 640;
const IDLE_BYTES: usize = 8 << 20;
struct Pending<T> {
    stream: T,
    arrived: Instant,
    bytes: Vec<u8>,
    line_len: usize,
}
impl<T: Read> Pending<T> {
    fn new(stream: T, arrived: Instant) -> Self {
        Self { stream, arrived, bytes: Vec::new(), line_len: 0 }
    }

    fn ready(&mut self, chunk: &mut [u8]) -> std::io::Result<bool> {
        let n = match self.stream.read(chunk) {
            Ok(0) => return Err(std::io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => n,
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) =>
                return Ok(false),
            Err(e) => return Err(e),
        };
        let old = self.bytes.len();
        self.bytes.extend_from_slice(&chunk[..n]);
        for i in old..self.bytes.len() {
            if self.bytes[i] == b'\n' {
                if self.line_len == 0 || (self.line_len == 1 && self.bytes[i-1] == b'\r') {
                    return Ok(true);
                }
                self.line_len = 0;
            } else {
                self.line_len += 1;
            }
        }
        if self.bytes.len() > MAX_HEADER_BYTES + MAX_LINE + 4 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(false)
    }
}

fn poll_heads<T: Read>(
    idle: &mut VecDeque<Pending<T>>,
    limit: Duration,
    mut dispatch: impl FnMut(Pending<T>),
) {
    let mut chunk = [0; 8192];
    let mut bytes = 0;
    for _ in 0..idle.len() {
        let mut p = idle.pop_front().unwrap();
        if p.arrived.elapsed() >= limit { continue }
        match p.ready(&mut chunk) {
            Ok(true) => dispatch(p),
            Ok(false) => {
                bytes += p.bytes.capacity();
                idle.push_back(p);
            }
            Err(_) => (),
        }
    }
    while bytes > IDLE_BYTES {
        let (largest, _) = idle.iter().enumerate().max_by_key(|(_, p)| p.bytes.len()).unwrap();
        bytes -= idle.remove(largest).unwrap().bytes.capacity();
    }
    while idle.len() > MAX_IDLE { idle.pop_front(); }
}

struct Reader {
    stream: Stream,
    buffer: Vec<u8>,
    deadline: Instant,
}

impl Reader {
    fn fill(&mut self) -> std::io::Result<usize> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut chunk = [0u8; 8 * 1024];
        let n = self.stream.read(&mut chunk)?;
        self.buffer.extend_from_slice(&chunk[..n]);
        Ok(n)
    }
    /// readline(65537): up to and including "\n", or what there is at the end of the stream.
    fn line(&mut self) -> std::io::Result<Vec<u8>> {
        let mut searched = 0;
        loop {
            if let Some(i) = self.buffer[searched..].iter().position(|&b| b == b'\n') {
                let end = (searched + i + 1).min(MAX_LINE + 1);
                return Ok(self.buffer.drain(..end).collect());
            }
            searched = self.buffer.len();
            if self.buffer.len() > MAX_LINE {
                return Ok(self.buffer.drain(..=MAX_LINE).collect());
            }
            if self.fill()? == 0 {
                return Ok(std::mem::take(&mut self.buffer));
            }
        }
    }
    /// read(n): n bytes, or fewer if the client closes first.
    fn exactly(&mut self, n: usize) -> std::io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(n.min(1 << 20));
        loop {
            let take = (n - out.len()).min(self.buffer.len());
            out.extend(self.buffer.drain(..take));
            if out.len() == n || self.fill()? == 0 {
                return Ok(out);
            }
        }
    }
}

pub fn reason(code: u16) -> (&'static str, &'static str) {
    match code {
        206 => ("PARTIAL CONTENT", ""),
        304 => ("NOT MODIFIED", ""),
        401 => ("UNAUTHORIZED", ""),
        405 => ("METHOD NOT ALLOWED", ""),
        409 => ("CONFLICT", ""),
        416 => ("REQUESTED RANGE NOT SATISFIABLE", ""),
        503 => ("SERVICE UNAVAILABLE", ""),
        200 => ("OK", "Request fulfilled, document follows"),
        301 => ("Moved Permanently", "Object moved permanently -- see URI list"),
        400 => ("Bad Request", "Bad request syntax or unsupported method"),
        403 => ("Forbidden", "Request forbidden -- authorization will not help"),
        404 => ("Not Found", "Nothing matches the given URI"),
        408 => ("Request Timeout", "Request timed out; try again later"),
        413 => ("Content Too Large", "Content is too large"),
        414 => ("URI Too Long", "URI is too long"),
        431 => ("Request Header Fields Too Large",
            "The server is unwilling to process the request because its header fields are too large"),
        501 => ("Not Implemented", "Server does not support this operation"),
        502 => ("Bad Gateway", "Invalid responses from another server/proxy"),
        505 => ("HTTP Version Not Supported", "Cannot fulfill request"),
        _ => ("Internal Server Error", "Server got itself in trouble"),
    }
}

use TcpStream as Stream;

use std::convert::identity as from_tcp;

fn stream_shutdown(stream: &Stream, how: Shutdown) -> std::io::Result<()> {
    stream.shutdown(how)
}

fn reset(stream: &Stream) {
    let _ = SockRef::from(stream).set_linger(Some(Duration::ZERO));
}

/// Writes one answer, with its time limits.
struct Writer<'a> {
    stream: &'a mut Stream,
    limits: Limits,
    began: Instant,
    progress: Instant,
}

impl Writer<'_> {
    fn all(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let mut rest = bytes;
        while !rest.is_empty() {
            match self.stream.write(&rest[..rest.len().min(16 * 1024)]) {
                Ok(0) => return Err(std::io::ErrorKind::WriteZero.into()),
                Ok(n) => {
                    rest = &rest[n..];
                    self.progress = Instant::now();
                }
                Err(e) if matches!(e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut |
                    std::io::ErrorKind::Interrupted) => {}
                Err(e) => return Err(e),
            }
            if !rest.is_empty() && (self.began.elapsed() > self.limits.answer
                || self.progress.elapsed() >= self.limits.write) {
                reset(self.stream);
                return Err(std::io::ErrorKind::TimedOut.into());
            }
        }
        Ok(())
    }
}

/// How one request is answered.
struct Exchange<'a> {
    server: &'a Server,
    reader: Reader,
    /// HTTP/0.9: only the body is sent.
    old: bool,
    /// self.command is HEAD (not yet set while the request line is read).
    head: bool,
}

impl Exchange<'_> {
    fn write(&mut self, code: u16, message: &str, headers: &[(&str, &str)], body: Body) -> std::io::Result<()> {
        let mut out = Vec::with_capacity(512);
        if !self.old {
            out.extend_from_slice(format!("HTTP/1.1 {code} ").as_bytes());
            out.extend(message.chars().map(|c| u8::try_from(c).unwrap_or(b'?')));
            let now = webdate::format(crate::time::now());
            out.extend_from_slice(format!("\r\nServer: planner\r\nConnection: close\r\nDate: {now}\r\n")
                .as_bytes());
            for (name, value) in headers {
                out.extend_from_slice(format!("{name}: ").as_bytes());
                out.extend(value.chars().map(|c| u8::try_from(c).unwrap_or(b'?')));
                out.extend_from_slice(b"\r\n");
            }
            out.extend_from_slice(b"\r\n");
        }
        let now = Instant::now();
        let mut writer = Writer { stream: &mut self.reader.stream, limits: self.server.limits, began: now,
            progress: now };
        writer.all(&out)?;
        if self.head {
            return Ok(());
        }
        match body {
            Body::Bytes(b) => writer.all(&b)?,
            Body::File(mut file, mut left) => {
                let mut chunk = [0u8; 16 * 1024];
                while left > 0 {
                    let want = usize::try_from(left).unwrap_or(usize::MAX).min(chunk.len());
                    let n = file.read(&mut chunk[..want])?;
                    if n == 0 {
                        // the file shrank: the announced length cannot be kept
                        reset(writer.stream);
                        return Err(std::io::ErrorKind::UnexpectedEof.into());
                    }
                    writer.all(&chunk[..n])?;
                    left -= n as u64;
                }
            }
        }
        Ok(())
    }

    fn send(&mut self, response: Response) -> std::io::Result<()> {
        let headers: Vec<(&str, &str)> = response.headers.iter().map(|h| (h.0, h.1.as_str())).collect();
        let status = response.status;
        self.write(status, reason(status).0, &headers, response.body)
    }
    /// send_error() of http.server: an HTML page.
    fn send_error(&mut self, code: u16, message: Option<&str>, explain: Option<&str>) -> std::io::Result<()> {
        let (short, usual) = reason(code);
        let explain = explain.unwrap_or(usual);
        let message = message.unwrap_or(short);
        let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let body = format!(
            "<!DOCTYPE HTML>\n<html lang=\"en\">\n    <head>\n        <meta charset=\"utf-8\">\n        \
                <title>Error response</title>\n    </head>\n    <body>\n        <h1>Error response</h1>\n        \
                <p>Error code: {code}</p>\n        <p>Message: {}.</p>\n        <p>Error code explanation: {code} \
                - {}.</p>\n    </body>\n</html>\n",
            escape(message),
            escape(explain)
        );
        let length = body.len().to_string();
        let headers = [("Connection", "close"), ("Content-Type", "text/html;charset=utf-8"), ("Content-Length",
            &length)];
        self.write(code, message, &headers, Body::Bytes(body.into_bytes()))
    }
}

fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn text(s: &[u32]) -> String {
    s.iter().filter_map(|&c| char::from_u32(c)).collect()
}

/// The header lines as Python's email parser reads them. Names are returned in lower case.
fn parse_headers(block: &str) -> Vec<(String, String)> {
    let mut lines = Vec::new();
    let mut rest = block;
    while !rest.is_empty() {
        let end = match rest.find(['\r', '\n']) {
            Some(i) if rest[i..].starts_with("\r\n") => i + 2,
            Some(i) => i + 1,
            None => rest.len(),
        };
        lines.push(&rest[..end]);
        rest = &rest[end..];
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut open = false;
    for line in lines {
        if line.starts_with([' ', '\t']) {
            if let (true, Some(last)) = (open, out.last_mut()) {
                last.1.push_str(line);
            }
            continue;
        }
        let from = line.starts_with("From ");
        let colon = line.find(':').filter(|&i| line[..i].bytes().all(|b| matches!(b, 33..=126)));
        if !from && colon.is_none() {
            break; // a blank line or one that is no header ends the headers
        }
        open = false;
        if let (false, Some(i)) = (from, colon.filter(|&i| i > 0)) {
            out.push((line[..i].to_ascii_lowercase(), line[i + 1..].to_string()));
            open = true;
        }
    }
    for (_, value) in &mut out {
        *value = value.trim_start_matches([' ', '\t', '\r', '\n']).trim_end_matches(['\r', '\n']).to_string();
    }
    out
}

/// Reads one request and answers it. Returns false when nothing was sent.
fn respond(x: &mut Exchange, arrived: Instant) -> std::io::Result<bool> {
    x.reader.deadline = arrived + x.server.limits.head;
    (x.old, x.head) = (false, false);
    let line = x.reader.line()?;
    if line.is_empty() {
        return Ok(false);
    }
    x.head = line.starts_with(b"HEAD ");
    if line.len() > MAX_LINE {
        x.send_error(414, None, None)?;
        return Ok(true);
    }
    let line = latin1(&line);
    let line = line.trim_end_matches(['\r', '\n']);
    let words: Vec<&str> = line.split(|c: char| py::is_space(c.into())).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Ok(false);
    }
    x.head=words[0]=="HEAD";
    // Malformed versions still receive a status line.
    x.old = false;
    let quoted = |s: &str| text(&py::repr(&crate::json::Value::text(s)));
    if words.len() >= 3 {
        let version = words[words.len() - 1];
        let numbers = version.strip_prefix("HTTP/").and_then(|v| {
            let parts: Vec<py::PyStr> = v.split('.').map(py::pystr).collect();
            let fine = |p: &py::PyStr| !p.is_empty() && p.len() <= 10 && p.iter().all(|&c| py::digit(c).is_some());
            (parts.len() == 2 && parts.iter().all(fine)).then(|| Some((py::int(&parts[0])?,
                py::int(&parts[1])?))).flatten()
        });
        let Some((major, _)) = numbers else {
            x.send_error(400, Some(&format!("Bad request version ({})", quoted(version))), None)?;
            return Ok(true);
        };
        if major >= 2 {
            let number = version.split_once('/').map_or("", |v| v.1);
            x.send_error(505, Some(&format!("Invalid HTTP version ({number})")), None)?;
            return Ok(true);
        }
        x.old = version == "HTTP/0.9";
    }
    if !(2..=3).contains(&words.len()) {
        x.send_error(400, Some(&format!("Bad request syntax ({})", quoted(line))), None)?;
        return Ok(true);
    }
    let (command, target) = (words[0].to_string(), words[1]);
    if words.len() == 2 && command != "GET" {
        x.send_error(400, Some(&format!("Bad HTTP/0.9 request type ({})", quoted(&command))), None)?;
        return Ok(true);
    }
    // from here on an error answer to HEAD has no body, as send_error() does it
    x.head = command == "HEAD";
    let target = if target.starts_with("//") { format!("/{}", target.trim_start_matches('/')) } else { target
        .to_string() };
    let mut block = String::new();
    let mut count = 0;
    loop {
        let line = x.reader.line()?;
        if line.len() > MAX_LINE {
            x.send_error(431, Some("Line too long"), Some("got more than 65536 bytes when reading header line"))?;
            return Ok(true);
        }
        count += 1;
        if count > MAX_HEADER_LINES || block.len() > MAX_HEADER_BYTES {
            x.send_error(431, Some("Too many headers"), Some("got more than 100 headers"))?;
            return Ok(true);
        }
        if matches!(line.as_slice(), b"\r\n" | b"\n" | b"") {
            break;
        }
        block.extend(line.iter().map(|&b| char::from(b)));
    }
    let request = Request { arrived, command, path: target, headers: parse_headers(&block) };
    let mut lengths=request.headers.iter().filter(|h|h.0=="content-length").map(|x|x.1.trim());
    let first=lengths.next().unwrap_or("0");
    if request.header("transfer-encoding").is_some() || first.parse::<usize>().is_err() || lengths.any(|v|v!=first){
        x.send_error(400,None,None)?;return Ok(true)
    }
    let app = x.server.app.clone();
    let limit = x.server.limits.body;
    let reply = catch_unwind(AssertUnwindSafe(|| {
        if request.command == "POST" {
            app.post(&request, &mut BodyReader { reader: &mut x.reader, limit })
        } else {
            app.get(&request)
        }
    }));
    match reply {
        Ok(Reply::Send(response)) => x.send(response)?,
        Err(_) => {
            let body = br#"{"error": "internal error"}"#.to_vec();
            let length = body.len().to_string();
            let headers = [("Content-Type", "application/json"), ("Content-Length", length.as_str())];
            x.write(500, "Internal Server Error", &headers, Body::Bytes(body))?;
        }
    }
    Ok(true)
}

fn handle(server: &Server, pending: Pending<TcpStream>) -> std::io::Result<()> {
    let Pending { stream, arrived, bytes, .. } = pending;
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(POLL.min(server.limits.write)))?;
    stream.set_nodelay(true)?;
    let reader = Reader { stream: from_tcp(stream), buffer: bytes, deadline: Instant::now() };
    let mut x = Exchange { server, reader, old: false, head: false };
    let result = respond(&mut x, arrived);
    if result.is_ok() {
        // Read what the client is still sending, or closing would reset the connection and lose the answer.
        let reader = &mut x.reader;
        let _ = stream_shutdown(&reader.stream,Shutdown::Write);
        reader.deadline = Instant::now() + Duration::from_secs(2);
        let mut drained = reader.buffer.len();
        while drained < DRAIN {
            reader.buffer.clear();
            match reader.fill() {
                Ok(n) if n > 0 => drained += n,
                _ => break,
            }
        }
    }
    result.map(|_| ())
}

#[cfg(test)]
#[path = "admission.rs"]
mod admission_tests;
