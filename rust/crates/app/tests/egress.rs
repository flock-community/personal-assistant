//! ADR 0002 and ADR 0020: every call that leaves the machine goes through the model gateway adapter. Not covered:
//! libraries that open their own connections, and a base URL overridden at start-up.

use std::path::{Path, PathBuf};

const CHOKEPOINT: &str = "crates/adapters/src/outbound/model";

// The ways Rust code in this workspace could open an outbound connection.
const OUTBOUND: [&str; 7] =
    ["reqwest", "TcpStream", "UdpSocket", "hyper::client", "ureq", "connect_async", "std::net::TcpStream"];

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

#[test]
fn only_the_model_gateway_opens_outbound_connections() {
    let root = workspace();
    let mut files = Vec::new();
    for krate in std::fs::read_dir(root.join("crates")).unwrap() {
        sources(&krate.unwrap().path().join("src"), &mut files);
    }
    let chokepoint = root.join(CHOKEPOINT);
    let mut offenders = Vec::new();
    for file in &files {
        if file.starts_with(&chokepoint) || *file == root.join("crates/adapters/src/outbound/model.rs") {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap();
        for pattern in OUTBOUND.iter().filter(|pattern| text.contains(*pattern)) {
            offenders.push(format!("{} uses {pattern}", file.strip_prefix(&root).unwrap().display()));
        }
    }
    assert!(!files.is_empty());
    assert!(offenders.is_empty(), "{offenders:?}");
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
