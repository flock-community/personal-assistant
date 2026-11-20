//! The key-value storage of each Extension (ADR 0051) against a real database file.

use pa_adapters::outbound::persistence::SqliteStore;
use pa_application::port::outbound::ExtensionStore;
use tempfile::TempDir;

#[test]
fn a_value_is_set_replaced_read_and_removed_per_extension_and_survives_a_reopen() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    let store = SqliteStore::open(&path).unwrap();

    assert_eq!(store.get("acme", "token").unwrap(), None);
    store.set("acme", "token", "one").unwrap();
    store.set("bolt", "token", "other").unwrap();
    store.set("acme", "token", "two").unwrap();
    store.set("acme", "note", "x").unwrap();

    assert_eq!(store.get("acme", "token").unwrap().as_deref(), Some("two"));
    assert_eq!(store.get("bolt", "token").unwrap().as_deref(), Some("other"));
    drop(store);
    let store = SqliteStore::open(&path).unwrap();
    assert_eq!(store.get("acme", "token").unwrap().as_deref(), Some("two"));
    store.remove("acme", "token").unwrap();
    store.remove("acme", "token").unwrap();
    assert_eq!(store.get("acme", "token").unwrap(), None);
    assert_eq!(store.get("acme", "note").unwrap().as_deref(), Some("x"));
    assert_eq!(store.get("bolt", "token").unwrap().as_deref(), Some("other"));
}
