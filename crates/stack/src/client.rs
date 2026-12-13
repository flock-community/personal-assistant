//! The built client of a packaged app, which has no Node for `vite preview` (ADR 0080). It serves `client/dist` with
//! `index.html` for any other path, and proxies the API paths to the backend and `/desktop` to the control endpoint at
//! the TCP level, as `vite preview` does, the reply stream's WebSocket included.
//!
//! ponytail: one request per connection (no keep-alive to the browser), no percent-decoding of paths, no compression
//! and no cache headers. Enough for one user on loopback and `tailscale serve`.

use std::{
    fs,
    io::{self, Read, Write},
    net::{Shutdown, TcpListener, TcpStream},
    path::{Component, Path, PathBuf},
    sync::Arc,
    thread,
    time::Duration,
};

use crate::stack::{BACKEND_PORT, CLIENT_PORT, CONTROL_PORT};

/// The first path segment of every endpoint in contract/session.ws, as in client/dev/api-prefixes.ts.
const API_PREFIXES: [&str; 29] = [
    "/approvals",
    "/archived-tasks",
    "/assistant",
    "/attachments",
    "/audit",
    "/blocked-calls",
    "/calendar",
    "/calendars",
    "/disclosures",
    "/facts",
    "/features",
    "/harness",
    "/mail",
    "/messages",
    "/models",
    "/modes",
    "/notebook",
    "/projects",
    "/personal-data",
    "/relations",
    "/rounds",
    "/sessions",
    "/subtasks",
    "/sync",
    "/tasks",
    "/transcription",
    "/transcriptions",
    "/vault",
    "/voice-notes",
];
const MAX_HEAD: usize = 64 * 1024;

/// Binds the client port on loopback and serves `dist` from a thread of its own until the process ends.
pub fn serve(dist: PathBuf) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", CLIENT_PORT))?;
    listen(listener, dist, BACKEND_PORT, CONTROL_PORT);
    Ok(())
}

fn listen(listener: TcpListener, dist: PathBuf, backend: u16, control: u16) {
    let dist = Arc::new(dist);
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let dist = dist.clone();
            thread::spawn(move || {
                let _ = answer(&dist, backend, control, stream);
            });
        }
    });
}

fn answer(dist: &Path, backend: u16, control: u16, mut browser: TcpStream) -> io::Result<()> {
    browser.set_read_timeout(Some(Duration::from_secs(30)))?;
    let (head, rest) = read_head(&mut browser)?;
    let (method, path) = request_line(&head);
    let upstream = match upstream(path) {
        Some(Upstream::Backend) => backend,
        Some(Upstream::Control) => control,
        None => return send_file(&mut browser, dist, method, path),
    };
    let Ok(mut server) = TcpStream::connect(("127.0.0.1", upstream)) else {
        return respond(&mut browser, "502 Bad Gateway", "text/plain", b"");
    };
    browser.set_read_timeout(None)?;
    server.write_all(upstream_head(&head).as_bytes())?;
    server.write_all(&rest)?;
    pipe(browser, server)
}

/// Copies bytes both ways until the server ends the response, or either side closes a WebSocket.
fn pipe(browser: TcpStream, server: TcpStream) -> io::Result<()> {
    let (mut from_browser, mut to_server) = (browser.try_clone()?, server.try_clone()?);
    thread::spawn(move || {
        let _ = io::copy(&mut from_browser, &mut to_server);
        let _ = to_server.shutdown(Shutdown::Write);
    });
    let (mut from_server, mut to_browser) = (&server, &browser);
    let _ = io::copy(&mut from_server, &mut to_browser);
    let _ = server.shutdown(Shutdown::Both);
    browser.shutdown(Shutdown::Both)
}

/// The request head up to its blank line, and the bytes of the body read with it.
fn read_head(stream: &mut TcpStream) -> io::Result<(String, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buffer.split_off(end + 4);
            return Ok((String::from_utf8_lossy(&buffer).into_owned(), rest));
        }
        if buffer.len() > MAX_HEAD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "request head too large"));
        }
        match stream.read(&mut chunk)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => buffer.extend_from_slice(&chunk[..n]),
        }
    }
}

fn request_line(head: &str) -> (&str, &str) {
    let mut parts = head.lines().next().unwrap_or_default().split_whitespace();
    let (method, target) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    (method, target.split(['?', '#']).next().unwrap_or_default())
}

#[derive(Debug, PartialEq, Eq)]
enum Upstream {
    Backend,
    Control,
}

/// Matches a prefix on whole segments, so a client route such as `/mailbox` would not reach the backend.
fn upstream(path: &str) -> Option<Upstream> {
    let under =
        |prefix: &str| path.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    if API_PREFIXES.iter().any(|prefix| under(prefix)) {
        Some(Upstream::Backend)
    } else if under("/desktop") {
        Some(Upstream::Control)
    } else {
        None
    }
}

/// The head with `Connection: close`, so the server ends its response by closing. A WebSocket upgrade passes as it is.
fn upstream_head(head: &str) -> String {
    let header = |line: &str| line.split_once(':').map_or("", |(name, _)| name.trim()).to_ascii_lowercase();
    if head.lines().any(|line| header(line) == "upgrade") {
        return head.to_owned();
    }
    let kept: Vec<&str> = head
        .trim_end()
        .lines()
        .filter(|line| !matches!(header(line).as_str(), "connection" | "keep-alive"))
        .collect();
    format!("{}\r\nConnection: close\r\n\r\n", kept.join("\r\n"))
}

fn send_file(stream: &mut TcpStream, dist: &Path, method: &str, path: &str) -> io::Result<()> {
    if !matches!(method, "GET" | "HEAD") {
        return respond(stream, "405 Method Not Allowed", "text/plain", b"");
    }
    let file = file_for(dist, path);
    let body = fs::read(&file)?;
    let body = if method == "HEAD" { &[][..] } else { &body };
    respond(stream, "200 OK", content_type(&file), body)
}

/// The file under `dist` a path names, or `index.html` for a client route, a directory or a path that leaves `dist`.
fn file_for(dist: &Path, path: &str) -> PathBuf {
    let relative = Path::new(path.trim_start_matches('/'));
    let inside = relative.components().all(|part| matches!(part, Component::Normal(_)));
    Some(dist.join(relative))
        .filter(|file| inside && file.is_file())
        .unwrap_or_else(|| dist.join("index.html"))
}

/// The types of the files a client build holds.
fn content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|ext| ext.to_str()).unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "txt" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn respond(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, io::BufRead, io::BufReader};

    #[test]
    fn proxies_the_prefixes_the_client_proxies() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client/dev/api-prefixes.ts");
        let text = fs::read_to_string(path).unwrap();
        let client: Vec<&str> =
            text.lines().filter_map(|line| line.trim().strip_prefix('"')?.strip_suffix("\",")).collect();
        assert_eq!(client, API_PREFIXES);
    }

    #[test]
    fn routes_by_whole_segments() {
        assert_eq!(upstream("/sessions"), Some(Upstream::Backend));
        assert_eq!(upstream("/sessions/1/stream"), Some(Upstream::Backend));
        assert_eq!(upstream("/desktop/state"), Some(Upstream::Control));
        assert_eq!(upstream("/mailbox"), None);
        assert_eq!(upstream("/"), None);
        assert_eq!(upstream("/assets/index.js"), None);
    }

    #[test]
    fn reads_the_path_without_its_query() {
        assert_eq!(request_line("GET /tasks?done=1 HTTP/1.1\r\n\r\n"), ("GET", "/tasks"));
    }

    #[test]
    fn closes_the_upstream_connection_unless_it_upgrades() {
        let head =
            "GET /tasks HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: keep-alive\r\nKeep-Alive: 5\r\n\r\n";
        assert_eq!(
            upstream_head(head),
            "GET /tasks HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
        );
        let upgrade = "GET /sessions/1/stream HTTP/1.1\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n";
        assert_eq!(upstream_head(upgrade), upgrade);
    }

    #[test]
    fn names_the_types_of_a_client_build() {
        assert_eq!(content_type(Path::new("a/index.html")), "text/html; charset=utf-8");
        assert_eq!(content_type(Path::new("assets/index-x.js")), "text/javascript; charset=utf-8");
        assert_eq!(content_type(Path::new("fonts/a.woff2")), "font/woff2");
        assert_eq!(content_type(Path::new("manifest.webmanifest")), "application/manifest+json");
    }

    #[test]
    fn a_path_outside_dist_gets_the_index() {
        let dist = Path::new("/srv/dist");
        assert_eq!(file_for(dist, "/../secret"), dist.join("index.html"));
    }

    fn get(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    /// A backend that answers one plain request with the head it got, and one upgrade by echoing a line.
    fn fake_backend() -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                thread::spawn(move || {
                    let mut reader = BufReader::new(&stream);
                    let mut head = String::new();
                    while !head.ends_with("\r\n\r\n") && reader.read_line(&mut head).is_ok_and(|n| n > 0) {}
                    let mut writer = &stream;
                    if head.contains("Upgrade: websocket") {
                        writer.write_all(b"HTTP/1.1 101 Switching Protocols\r\n\r\n").unwrap();
                        let mut line = String::new();
                        reader.read_line(&mut line).unwrap();
                        writer.write_all(format!("echo {line}").as_bytes()).unwrap();
                    } else {
                        let reply =
                            format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{head}", head.len());
                        writer.write_all(reply.as_bytes()).unwrap();
                    }
                });
            }
        });
        port
    }

    #[test]
    fn serves_the_build_and_proxies_the_api() {
        let dist = env::temp_dir().join(format!("pa-stack-client-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dist);
        fs::create_dir_all(dist.join("assets")).unwrap();
        fs::write(dist.join("index.html"), "<html>client</html>").unwrap();
        fs::write(dist.join("assets/app.js"), "run()").unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        listen(listener, dist.clone(), fake_backend(), closed);

        let file = get(port, "GET /assets/app.js HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(file.starts_with("HTTP/1.1 200 OK\r\n"), "{file}");
        assert!(file.contains("content-type: text/javascript") && file.ends_with("\r\n\r\nrun()"), "{file}");

        let spa = get(port, "GET /chat/42 HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(spa.contains("text/html") && spa.ends_with("<html>client</html>"), "{spa}");

        let api = get(port, "GET /tasks?open=1 HTTP/1.1\r\nHost: x\r\nConnection: keep-alive\r\n\r\n");
        assert!(api.starts_with("HTTP/1.1 200 OK\r\n"), "{api}");
        assert!(api.ends_with("GET /tasks?open=1 HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"), "{api}");

        let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
        socket
            .write_all(
                b"GET /sessions/1/stream HTTP/1.1\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\nhi\n",
            )
            .unwrap();
        let mut reply = String::new();
        socket.read_to_string(&mut reply).unwrap();
        assert_eq!(reply, "HTTP/1.1 101 Switching Protocols\r\n\r\necho hi\n");

        let desktop = get(port, "GET /desktop/state HTTP/1.1\r\n\r\n");
        assert!(desktop.starts_with("HTTP/1.1 502 Bad Gateway\r\n"), "{desktop}");
        let _ = fs::remove_dir_all(&dist);
    }
}
