use chrono::{DateTime, Utc};
use pa_adapters::outbound::persistence::{OpenError, SqliteStore};
use pa_application::port::outbound::FactStore;
use pa_domain::model::{Fact, FactId, MessageId, Provenance, Subject};
use tempfile::TempDir;

const PASSPHRASE: &str = "correct horse battery";

fn fact(statement: &str) -> Fact {
    Fact {
        id: FactId::mint(),
        statement: statement.into(),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: "2026-01-01T00:00:00Z".parse::<DateTime<Utc>>().unwrap(),
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: Some(vec![0.1, -0.2, 0.3]),
        part: None,
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

#[test]
fn an_encrypted_database_keeps_its_facts_and_its_recall_across_a_reopen() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    {
        let store = SqliteStore::open_encrypted(&path, PASSPHRASE).unwrap();
        store.save(&fact("The user has not told their manager about the offer")).unwrap();
    }

    let store = SqliteStore::open_encrypted(&path, PASSPHRASE).unwrap();

    let by_keyword = store.search_by_keyword("manager offer", 5, 0.0).unwrap();
    assert_eq!(by_keyword.len(), 1);
    let by_embedding = store.search_by_embedding(&[0.1, -0.2, 0.3], 5, 1.0).unwrap();
    assert_eq!(by_embedding.len(), 1);
}

#[test]
fn nothing_readable_is_on_disk() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    {
        let store = SqliteStore::open_encrypted(&path, PASSPHRASE).unwrap();
        store.save(&fact("The user has not told their manager about the offer")).unwrap();
    }

    let bytes = std::fs::read(&path).unwrap();

    assert!(!bytes.starts_with(b"SQLite format 3"));
    for word in ["manager", "offer", "facts", "sqlite_master"] {
        assert!(!contains(&bytes, word.as_bytes()), "{word} is readable in the file");
    }
}

#[test]
fn a_wrong_passphrase_or_a_plain_file_does_not_open() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    SqliteStore::open_encrypted(&path, PASSPHRASE).unwrap();

    assert!(matches!(
        SqliteStore::open_encrypted(&path, "not the passphrase"),
        Err(OpenError::WrongPassphrase)
    ));
    assert!(SqliteStore::open(&path).is_err());

    let plain = dir.path().join("plain.db");
    SqliteStore::open(&plain).unwrap();
    assert!(matches!(SqliteStore::open_encrypted(&plain, PASSPHRASE), Err(OpenError::NotEncrypted)));
}

#[test]
fn a_passphrase_with_quotes_works() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("assistant.db");
    let passphrase = "it's a \"quoted\"; passphrase -- really";
    SqliteStore::open_encrypted(&path, passphrase).unwrap();

    SqliteStore::open_encrypted(&path, passphrase).unwrap();
}

#[test]
fn an_imported_plain_database_keeps_its_facts_and_its_recall_and_the_plain_file_stays() {
    let dir = TempDir::new().unwrap();
    let plain = dir.path().join("plain.db");
    {
        let store = SqliteStore::open(&plain).unwrap();
        store.save(&fact("The user has not told their manager about the offer")).unwrap();
    }
    let before = std::fs::read(&plain).unwrap();
    let encrypted = dir.path().join("assistant.db");

    SqliteStore::import_plain(&plain, &encrypted, PASSPHRASE).unwrap();

    assert_eq!(std::fs::read(&plain).unwrap(), before);
    let bytes = std::fs::read(&encrypted).unwrap();
    assert!(!contains(&bytes, b"manager"));
    let store = SqliteStore::open_encrypted(&encrypted, PASSPHRASE).unwrap();
    assert_eq!(store.search_by_keyword("manager offer", 5, 0.0).unwrap().len(), 1);
    assert_eq!(store.search_by_embedding(&[0.1, -0.2, 0.3], 5, 1.0).unwrap().len(), 1);
    store.save(&fact("The user starts at the new job in March")).unwrap();
    assert_eq!(store.search_by_keyword("March job", 5, 0.0).unwrap().len(), 1);
}

#[test]
fn an_import_does_not_overwrite_and_takes_only_a_plain_database() {
    let dir = TempDir::new().unwrap();
    let plain = dir.path().join("plain.db");
    SqliteStore::open(&plain).unwrap();
    let encrypted = dir.path().join("assistant.db");
    SqliteStore::open_encrypted(&encrypted, PASSPHRASE).unwrap();
    let before = std::fs::read(&encrypted).unwrap();

    assert!(SqliteStore::import_plain(&plain, &encrypted, PASSPHRASE).is_err());
    assert_eq!(std::fs::read(&encrypted).unwrap(), before);

    let target = dir.path().join("other.db");
    assert!(SqliteStore::import_plain(&encrypted, &target, PASSPHRASE).is_err());
    assert!(SqliteStore::import_plain(&dir.path().join("missing.db"), &target, PASSPHRASE).is_err());
    assert!(!target.exists());
}
