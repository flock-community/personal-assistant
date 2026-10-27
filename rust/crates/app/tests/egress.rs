//! ADR 0002 and ADR 0020: every model call goes through the model gateway adapter, every other call that leaves the
//! machine goes through the OutboundPort to a Connector adapter, which speaks to its own process over stdio, and the
//! calendar adapter is the one exception that reaches its configured host (ADR 0023). The Gmail Connector is a program
//! of its own that the backend starts; its HTTP module is the only place it reaches Google from (ADR 0022). Not
//! covered: libraries that open their own connections, and a base URL overridden at start-up.

use std::path::{Path, PathBuf};

use regex::Regex;

// The ways Rust code in this workspace could open an outbound connection.
const OUTBOUND: [&str; 7] =
    ["reqwest", "TcpStream", "UdpSocket", "hyper::client", "ureq", "connect_async", "std::net::TcpStream"];

// The ways it could start a process.
const PROCESS: [&str; 3] = ["process::Command", "Command::new", "tokio::process"];

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

fn all_sources() -> Vec<PathBuf> {
    let mut files = Vec::new();
    for krate in std::fs::read_dir(workspace().join("crates")).unwrap() {
        sources(&krate.unwrap().path().join("src"), &mut files);
    }
    assert!(!files.is_empty());
    files
}

/// The files outside `allowed` that use one of `patterns`.
fn offenders(patterns: &[&str], allowed: &[&str]) -> Vec<String> {
    let root = workspace();
    let allowed: Vec<PathBuf> = allowed.iter().map(|path| root.join(path)).collect();
    let mut found = Vec::new();
    for file in all_sources() {
        if allowed.iter().any(|path| file.starts_with(path)) {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for pattern in patterns.iter().filter(|pattern| text.contains(*pattern)) {
            found.push(format!("{} uses {pattern}", file.strip_prefix(&root).unwrap().display()));
        }
    }
    found
}

#[test]
fn only_the_model_gateway_the_calendar_adapter_and_the_gmail_connectors_http_module_open_outbound_connections()
 {
    let found = offenders(
        &OUTBOUND,
        &[
            "crates/adapters/src/outbound/model",
            "crates/adapters/src/outbound/model.rs",
            "crates/adapters/src/outbound/calendar.rs",
            "crates/connector-gmail/src/http.rs",
        ],
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_only_place_that_starts_a_process_is_the_connector_process() {
    let found = offenders(&PROCESS, &["crates/adapters/src/outbound/connector/process.rs"]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn the_calendar_adapter_does_not_follow_redirects() {
    let calendar =
        std::fs::read_to_string(workspace().join("crates/adapters/src/outbound/calendar.rs")).unwrap();
    assert!(calendar.contains("redirect::Policy::none()"));
}

#[test]
fn only_the_outbound_port_calls_a_connector_which_is_how_every_call_gets_its_approval_and_disclosure() {
    let call = Regex::new(r"connector\w*(\(\))?\s*\.\s*call\s*\(").unwrap();
    let root = workspace();
    let allowed = [
        root.join("crates/application/src/service/outbound.rs"),
        root.join("crates/application/src/testing.rs"),
        root.join("crates/adapters/src/outbound/connector"),
    ];
    let found: Vec<String> = all_sources()
        .into_iter()
        .filter(|file| !allowed.iter().any(|path| file.starts_with(path)))
        .filter(|file| call.is_match(&std::fs::read_to_string(file).unwrap()))
        .map(|file| file.strip_prefix(&root).unwrap().display().to_string())
        .collect();
    assert!(found.is_empty(), "{found:?}");
    assert!(call.is_match("target.connector.call(tool, &call.arguments)"));
}

#[test]
fn only_the_adapters_crate_depends_on_an_http_client() {
    let root = workspace();
    for krate in ["domain", "application", "web", "app"] {
        let manifest = std::fs::read_to_string(root.join("crates").join(krate).join("Cargo.toml")).unwrap();
        let dependencies = manifest.split("[dev-dependencies]").next().unwrap();
        assert!(!dependencies.contains("reqwest"), "{krate} depends on reqwest");
    }
}

#[test]
fn the_calendar_address_and_the_gmail_credentials_are_in_no_committed_file() {
    let example = std::fs::read_to_string(workspace().join("config.example.toml")).unwrap();
    assert!(!example.contains("ics_url"));
    assert!(!example.contains("refresh_token"));
    assert!(example.contains("[connectors.gmail]\nenabled = false"));
}
