//! Starts the real program with the invented demo timetable and talks to it over loopback.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    port: u16,
    dir: std::path::PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Server {
    fn start(name: &str, env: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("planner-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let child = Command::new(env!("CARGO_BIN_EXE_planner"))
            .args(["web", "--demo", "--host", "127.0.0.1", "--port", &port.to_string()])
            .current_dir(&dir)
            .env_remove("PLANNER_WEB_PASSWORD")
            .env_remove("PLANNER_CORS_ORIGINS")
            .envs(env.iter().copied())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let server = Server { child, port, dir };
        let start = Instant::now();
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(start.elapsed() < Duration::from_secs(10), "server did not start");
            std::thread::sleep(Duration::from_millis(20));
        }
        server
    }

    fn get(&self, path: &str, origin: Option<&str>) -> String {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let origin = origin.map(|o| format!("Origin: {o}\r\n")).unwrap_or_default();
        write!(tcp, "GET {path} HTTP/1.1\r\nHost: localhost\r\n{origin}Connection: close\r\n\r\n").unwrap();
        let mut out = vec![];
        tcp.read_to_end(&mut out).unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }
}

#[test]
fn no_origin_may_read_the_tile_by_default() {
    let server = Server::start("default", &[]);
    let answer = server.get("/launcher-status", Some("https://start.example.test"));
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(answer.contains("Vary: Origin"), "{answer}");
    assert!(!answer.contains("Access-Control-Allow-Origin"), "{answer}");
}

#[test]
fn only_listed_origins_may_read_the_tile() {
    let server = Server::start(
        "listed",
        &[("PLANNER_CORS_ORIGINS", " https://start.example.test , http://192.0.2.10:8080,")],
    );
    for origin in ["https://start.example.test", "http://192.0.2.10:8080"] {
        let answer = server.get("/launcher-status", Some(origin));
        assert!(answer.contains(&format!("Access-Control-Allow-Origin: {origin}\r\n")), "{answer}");
    }
    for origin in [
        "https://start.example.test/",
        "http://start.example.test",
        "https://start.example.test.evil.example",
        "https://START.example.test",
        "null",
        "",
    ] {
        let answer = server.get("/launcher-status", Some(origin));
        assert!(!answer.contains("Access-Control-Allow-Origin"), "{origin}: {answer}");
    }
    assert!(!server.get("/api/status", Some("https://start.example.test")).contains("Access-Control-Allow-Origin"));
}

#[test]
fn a_password_protects_everything_but_the_tile() {
    let server = Server::start("password", &[("PLANNER_WEB_PASSWORD", "test-only")]);
    assert!(server.get("/", None).starts_with("HTTP/1.1 401"));
    assert!(server.get("/api/status", None).starts_with("HTTP/1.1 401"));
    assert!(server.get("/launcher-status", None).starts_with("HTTP/1.1 200"));
}

#[test]
fn the_page_and_its_scripts_are_served() {
    let server = Server::start("page", &[]);
    for path in ["/", "/result", "/static/app.js", "/static/result.js", "/static/style.css"] {
        let answer = server.get(path, None);
        assert!(answer.starts_with("HTTP/1.1 200"), "{path}: {answer}");
    }
    assert!(server.get("/static/../Cargo.toml", None).starts_with("HTTP/1.1 404"));
}
