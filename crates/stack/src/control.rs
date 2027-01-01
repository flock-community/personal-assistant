//! The client's Update and Restart over HTTP on loopback, so the same buttons work in the window and in a browser
//! (the phone through `tailscale serve`). `vite preview` proxies `/desktop` here. The desktop app and the headless
//! `pa-stack` serve it alike; each says through [`Host`] how it relaunches.

use std::{
    io::{self, BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    thread,
    time::Duration,
};

use serde::Serialize;

use crate::{
    release::{Channel, Version},
    stack::{CONTROL_PORT, Check, Stack},
};

/// What runs the stack: the desktop app or the headless runner.
pub trait Host: Send + Sync + 'static {
    /// Whether a relaunch would run a newer build of the runner.
    fn relaunch_pending(&self) -> bool;
    /// Starts the runner again. The new runner takes the model server over, so the model stays loaded.
    fn relaunch(&self);
}

/// A header a page of another origin cannot send without a preflight this server never answers, so only the client
/// can start an update, a restart or a relaunch.
const CONFIRM_HEADER: &str = "x-desktop-control";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopState {
    update_available: bool,
    /// Epoch seconds of the copy of the database that Update puts back, on the way from a test drive.
    restores_from: Option<u64>,
    relaunch_pending: bool,
    /// The step running now, while a start, restart or update holds the stack.
    busy: Option<String>,
    channel: Channel,
    version: Option<Version>,
}

fn state(stack: &Stack, host: &dyn Host) -> DesktopState {
    DesktopState {
        update_available: stack.update_available(),
        restores_from: stack.restores_from(),
        relaunch_pending: host.relaunch_pending(),
        busy: stack.busy(),
        channel: stack.channel(),
        version: stack.version(),
    }
}

#[derive(Serialize)]
struct CheckReply {
    outcome: Check,
}

#[derive(Debug, PartialEq, Eq)]
enum Route {
    State,
    Check,
    Follow(Channel),
    Update,
    Relaunch,
    Restart,
    Forbidden,
    NotFound,
}

pub fn serve(stack: Arc<Stack>, host: impl Host) {
    match TcpListener::bind(("127.0.0.1", CONTROL_PORT)) {
        Ok(listener) => listen(listener, stack, Arc::new(host)),
        Err(e) => stack
            .note(&format!(":{CONTROL_PORT} is in use ({e}); a browser cannot update or restart the app")),
    }
}

fn listen(listener: TcpListener, stack: Arc<Stack>, host: Arc<dyn Host>) {
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (stack, host) = (stack.clone(), host.clone());
            thread::spawn(move || {
                let _ = answer(&stack, host.as_ref(), stream);
            });
        }
    });
}

fn answer(stack: &Arc<Stack>, host: &dyn Host, mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let (method, path, confirmed) = read_request(&mut BufReader::new(&stream))?;
    let (status, body) = match route(&method, &path, confirmed) {
        Route::State => ("200 OK", Some(serde_json::to_string(&state(stack, host))?)),
        Route::Follow(channel) => match stack.set_channel(channel) {
            Ok(()) => ("200 OK", Some(serde_json::to_string(&state(stack, host))?)),
            Err(e) => {
                stack.note(&format!("could not save the update channel: {e}"));
                ("500 Internal Server Error", None)
            }
        },
        Route::Check => {
            let outcome = stack.check_for_updates();
            ("200 OK", Some(serde_json::to_string(&CheckReply { outcome })?))
        }
        Route::Update => {
            stack.update();
            ("202 Accepted", None)
        }
        Route::Relaunch => {
            stack.note("relaunching the app");
            host.relaunch();
            ("202 Accepted", None)
        }
        Route::Restart => {
            stack.restart();
            ("202 Accepted", None)
        }
        Route::Forbidden => ("403 Forbidden", None),
        Route::NotFound => ("404 Not Found", None),
    };
    let body = body.unwrap_or_default();
    write!(
        stream,
        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncache-control: no-store\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// The method, the path and whether the request carries the confirm header. The client's requests have no body.
fn read_request(reader: &mut impl BufRead) -> io::Result<(String, String, bool)> {
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, path) =
        (parts.next().unwrap_or_default().to_owned(), parts.next().unwrap_or_default().to_owned());
    let mut confirmed = false;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim_end().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.trim().eq_ignore_ascii_case(CONFIRM_HEADER)
            && value.trim() == "1"
        {
            confirmed = true;
        }
    }
    Ok((method, path, confirmed))
}

fn route(method: &str, path: &str, confirmed: bool) -> Route {
    match (method, path) {
        ("GET", "/desktop/state") => Route::State,
        (
            "POST",
            "/desktop/check"
            | "/desktop/channel/stable"
            | "/desktop/channel/latest"
            | "/desktop/channel/test-drive"
            | "/desktop/update"
            | "/desktop/relaunch"
            | "/desktop/restart",
        ) if !confirmed => Route::Forbidden,
        ("POST", "/desktop/check") => Route::Check,
        ("POST", "/desktop/channel/stable") => Route::Follow(Channel::Stable),
        ("POST", "/desktop/channel/latest") => Route::Follow(Channel::Latest),
        ("POST", "/desktop/channel/test-drive") => Route::Follow(Channel::TestDrive),
        ("POST", "/desktop/update") => Route::Update,
        ("POST", "/desktop/relaunch") => Route::Relaunch,
        ("POST", "/desktop/restart") => Route::Restart,
        _ => Route::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, sync::mpsc};

    #[test]
    fn reads_the_method_path_and_confirm_header() {
        let request = "POST /desktop/update HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Desktop-Control: 1\r\n\r\n";
        let parsed = read_request(&mut request.as_bytes()).unwrap();
        assert_eq!(parsed, ("POST".into(), "/desktop/update".into(), true));
    }

    #[test]
    fn a_post_without_the_confirm_header_is_refused() {
        assert_eq!(route("POST", "/desktop/update", false), Route::Forbidden);
        assert_eq!(route("POST", "/desktop/relaunch", false), Route::Forbidden);
        assert_eq!(route("POST", "/desktop/restart", false), Route::Forbidden);
        assert_eq!(route("POST", "/desktop/channel/latest", false), Route::Forbidden);
        assert_eq!(route("POST", "/desktop/restart", true), Route::Restart);
        assert_eq!(route("POST", "/desktop/channel/latest", true), Route::Follow(Channel::Latest));
        assert_eq!(route("POST", "/desktop/channel/nightly", true), Route::NotFound);
        assert_eq!(route("POST", "/desktop/channel/test-drive", false), Route::Forbidden);
        assert_eq!(route("POST", "/desktop/channel/test-drive", true), Route::Follow(Channel::TestDrive));
        assert_eq!(route("POST", "/desktop/update", true), Route::Update);
    }

    #[test]
    fn only_the_state_is_read_with_get() {
        assert_eq!(route("GET", "/desktop/state", false), Route::State);
        assert_eq!(route("GET", "/desktop/update", true), Route::NotFound);
    }

    struct FakeHost {
        pending: bool,
        relaunched: mpsc::Sender<()>,
    }

    impl Host for FakeHost {
        fn relaunch_pending(&self) -> bool {
            self.pending
        }

        fn relaunch(&self) {
            self.relaunched.send(()).unwrap();
        }
    }

    fn request(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    #[test]
    fn answers_the_state_and_relaunches_through_the_host() {
        let dir = std::env::temp_dir().join(format!("pa-stack-control-{}", std::process::id()));
        let stack = Stack::new(dir.clone(), &dir, Box::new(|_| {})).unwrap();
        let (relaunched, relaunches) = mpsc::channel();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listen(listener, stack, Arc::new(FakeHost { pending: true, relaunched }));

        let state = request(port, "GET /desktop/state HTTP/1.1\r\n\r\n");
        assert!(state.starts_with("HTTP/1.1 200 OK\r\n"), "{state}");
        let body = state.split_once("\r\n\r\n").unwrap().1;
        assert_eq!(
            body,
            r#"{"updateAvailable":false,"restoresFrom":null,"relaunchPending":true,"busy":null,"channel":"stable","version":null}"#
        );

        let refused = request(port, "POST /desktop/channel/latest HTTP/1.1\r\n\r\n");
        assert!(refused.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{refused}");
        assert_eq!(Channel::read(&dir), Channel::Stable);

        let chosen = request(port, "POST /desktop/channel/latest HTTP/1.1\r\nx-desktop-control: 1\r\n\r\n");
        assert!(chosen.starts_with("HTTP/1.1 200 OK\r\n"), "{chosen}");
        assert!(chosen.contains(r#""channel":"latest""#), "{chosen}");
        assert_eq!(Channel::read(&dir), Channel::Latest);

        let refused = request(port, "POST /desktop/relaunch HTTP/1.1\r\n\r\n");
        assert!(refused.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{refused}");
        assert!(relaunches.try_recv().is_err());

        let accepted = request(port, "POST /desktop/relaunch HTTP/1.1\r\nx-desktop-control: 1\r\n\r\n");
        assert!(accepted.starts_with("HTTP/1.1 202 Accepted\r\n"), "{accepted}");
        relaunches.recv_timeout(Duration::from_secs(5)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
