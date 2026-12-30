//! What the assistant needs from the world does not depend on how it is driven: the outbound ports and their adapters
//! know nothing of the inbound ports. An inbound port may name a type of an outbound one.

use std::path::{Path, PathBuf};

fn sources(path: PathBuf) -> Vec<PathBuf> {
    if path.is_dir() {
        std::fs::read_dir(path).unwrap().flat_map(|entry| sources(entry.unwrap().path())).collect()
    } else {
        vec![path]
    }
}

#[test]
fn the_outbound_ports_and_adapters_do_not_name_the_inbound_ports() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let found: Vec<PathBuf> = ["application/src/port/outbound.rs", "adapters/src/outbound"]
        .into_iter()
        .flat_map(|path| sources(crates.join(path)))
        .filter(|file| {
            let text = std::fs::read_to_string(file).unwrap_or_default();
            text.contains("port::inbound") || text.contains("super::inbound")
        })
        .collect();
    assert!(found.is_empty(), "{found:?}");
}
