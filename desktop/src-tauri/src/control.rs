//! The client's Update and Restart over HTTP on loopback, so the same buttons work in the window and in a browser
//! (the phone through `tailscale serve`). `vite preview` proxies `/desktop` here.

use std::{
    io::{self, BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    thread,
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::{
    Launched,
    stack::{CONTROL_PORT, Check, Stack},
};

/// A header a page of another origin cannot send without a preflight this server never answers, so only the client
/// can start an update or a relaunch.
const CONFIRM_HEADER: &str = "x-desktop-control";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopState {
    update_available: bool,
    relaunch_pending: bool,
    /// The step running now, while a start, restart or update holds the stack.
    busy: Option<String>,
}

#[derive(Serialize)]
struct CheckReply {
    outcome: Check,
}

#[derive(Debug, PartialEq, Eq)]
enum Route {
    State,
    Check,
    Update,
    Relaunch,
    Forbidden,
    NotFound,
}

pub fn serve(app: AppHandle) {
    let stack = app.state::<Arc<Stack>>().inner().clone();
    let listener = match TcpListener::bind(("127.0.0.1", CONTROL_PORT)) {
        Ok(listener) => listener,
        Err(e) => {
            stack.note(&format!(
                ":{CONTROL_PORT} is in use ({e}); a browser cannot update or restart the app"
            ));
            return;
        }
    };
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let app = app.clone();
            thread::spawn(move || {
                let _ = answer(&app, stream);
            });
        }
    });
}

fn answer(app: &AppHandle, mut stream: TcpStream) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let (method, path, confirmed) = read_request(&mut BufReader::new(&stream))?;
    let stack = app.state::<Arc<Stack>>();
    let (status, body) = match route(&method, &path, confirmed) {
        Route::State => {
            let state = DesktopState {
                update_available: stack.update_available(),
                relaunch_pending: app.state::<Launched>().relaunch_pending(),
                busy: stack.busy(),
            };
            ("200 OK", Some(serde_json::to_string(&state)?))
        }
        Route::Check => {
            let stack = stack.inner().clone();
            let outcome = stack.check_for_updates();
            ("200 OK", Some(serde_json::to_string(&CheckReply { outcome })?))
        }
        Route::Update => {
            stack.update();
            ("202 Accepted", None)
        }
        Route::Relaunch => {
            stack.note("relaunching the app");
            // The relaunched app takes the model server over, so the model stays loaded.
            crate::keep_model_server_without_asking(app, true);
            app.request_restart();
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
        ("POST", "/desktop/check" | "/desktop/update" | "/desktop/relaunch") if !confirmed => {
            Route::Forbidden
        }
        ("POST", "/desktop/check") => Route::Check,
        ("POST", "/desktop/update") => Route::Update,
        ("POST", "/desktop/relaunch") => Route::Relaunch,
        _ => Route::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(route("POST", "/desktop/update", true), Route::Update);
    }

    #[test]
    fn only_the_state_is_read_with_get() {
        assert_eq!(route("GET", "/desktop/state", false), Route::State);
        assert_eq!(route("GET", "/desktop/update", true), Route::NotFound);
    }
}
