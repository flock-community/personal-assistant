//! ADR 0030: the user's own database is a SQLCipher file that only its key opens; a plain one is encrypted in place.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use pa_adapters::outbound::persistence::{DatabaseKey, KeyFile, KeyStore, SqliteStore};
use pa_application::port::outbound::FactStore;
use pa_domain::model::{Fact, FactId, MessageId, Provenance, Subject};
use rusqlite::Connection;
use tempfile::TempDir;

const STATEMENT: &str = "I keep the spare key under the blue flowerpot";

struct Place {
    dir: TempDir,
}

impl Place {
    fn new() -> Self {
        Self { dir: TempDir::new().unwrap() }
    }

    fn database(&self) -> PathBuf {
        self.dir.path().join("data").join("assistant.db")
    }

    fn database_in_dir(&self) -> PathBuf {
        let path = self.database();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        path
    }

    fn keys(&self) -> KeyFile {
        KeyFile::new(self.key_file())
    }

    fn key_file(&self) -> PathBuf {
        self.dir.path().join("config").join("database.key")
    }

    fn bytes(&self) -> Vec<u8> {
        std::fs::read(self.database()).unwrap()
    }
}

fn fact() -> Fact {
    let at: DateTime<Utc> = "2026-01-01T00:00:00Z".parse().unwrap();
    Fact {
        id: FactId::mint(),
        statement: STATEMENT.into(),
        subject: Subject::User,
        provenance: Provenance::Asserted,
        valid_from: at,
        valid_to: None,
        thread_id: None,
        message_id: MessageId::mint(),
        embedding: Some(vec![0.1, -0.2, 0.3]),
        part: None,
        linked_to: None,
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

fn is_plain(bytes: &[u8]) -> bool {
    bytes.starts_with(b"SQLite format 3\0")
}

fn plain_sqlite_reads(path: &Path) -> bool {
    Connection::open(path)
        .and_then(|c| c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)))
        .is_ok()
}

fn finds_by_keyword(store: &SqliteStore, saved: &Fact) -> bool {
    store.search_by_keyword("flowerpot", 10, 0.0).unwrap().iter().any(|f| f.id == saved.id)
}

#[test]
fn an_encrypted_database_holds_no_plain_text_and_opens_only_with_its_key() {
    let place = Place::new();
    let saved = fact();
    {
        let store = SqliteStore::open_encrypted(&place.database_in_dir(), &place.keys()).unwrap();
        FactStore::save(&store, &saved).unwrap();
    }

    let bytes = place.bytes();
    assert!(!is_plain(&bytes));
    assert!(!contains(&bytes, b"flowerpot"));
    assert!(!contains(&bytes, b"CREATE TABLE"));
    assert!(!plain_sqlite_reads(&place.database()));
    assert!(SqliteStore::open(&place.database()).is_err());

    let store = SqliteStore::open_encrypted(&place.database(), &place.keys()).unwrap();
    assert_eq!(store.find_by_id(saved.id).unwrap(), Some(saved.clone()));
    assert!(finds_by_keyword(&store, &saved));
}

#[test]
fn the_key_file_is_created_for_the_user_alone() {
    let place = Place::new();
    drop(SqliteStore::open_encrypted(&place.database_in_dir(), &place.keys()).unwrap());

    let key = place.keys().load().unwrap().unwrap();
    assert_eq!(DatabaseKey::from_hex(&std::fs::read_to_string(place.key_file()).unwrap()).unwrap(), key);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&place.key_file()), 0o600);
        assert_eq!(mode(place.key_file().parent().unwrap()), 0o700);
    }
}

#[test]
fn a_plain_database_is_encrypted_in_place_and_keeps_its_rows_and_its_keyword_index() {
    let place = Place::new();
    let path = place.database_in_dir();
    let saved = fact();
    {
        let store = SqliteStore::open(&path).unwrap();
        FactStore::save(&store, &saved).unwrap();
    }
    assert!(is_plain(&place.bytes()));

    let store = SqliteStore::open_encrypted(&path, &place.keys()).unwrap();

    assert!(!is_plain(&place.bytes()));
    assert!(!contains(&place.bytes(), b"flowerpot"));
    assert_eq!(store.find_by_id(saved.id).unwrap(), Some(saved.clone()));
    assert!(finds_by_keyword(&store, &saved));
    let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name != "assistant.db")
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn an_encrypted_database_without_its_key_stops_the_start_and_no_new_key_is_made() {
    let place = Place::new();
    let path = place.database_in_dir();
    drop(SqliteStore::open_encrypted(&path, &place.keys()).unwrap());
    let before = place.bytes();
    let elsewhere = KeyFile::new(place.dir.path().join("other").join("database.key"));

    let error = SqliteStore::open_encrypted(&path, &elsewhere).err().unwrap();

    assert!(error.0.contains("holds no key"), "{}", error.0);
    assert_eq!(elsewhere.load().unwrap(), None);
    assert_eq!(place.bytes(), before);
}

#[test]
fn a_wrong_key_does_not_open_the_database() {
    let place = Place::new();
    let path = place.database_in_dir();
    drop(SqliteStore::open_encrypted(&path, &place.keys()).unwrap());
    let other = KeyFile::new(place.dir.path().join("other.key"));
    other.save(&DatabaseKey::generate().unwrap()).unwrap();

    let error = SqliteStore::open_encrypted(&path, &other).err().unwrap();

    assert!(error.0.contains("does not open the database"), "{}", error.0);
}

#[cfg(unix)]
#[test]
fn a_key_file_that_others_can_read_is_refused() {
    use std::os::unix::fs::PermissionsExt as _;
    let place = Place::new();
    place.keys().save(&DatabaseKey::generate().unwrap()).unwrap();
    std::fs::set_permissions(place.key_file(), std::fs::Permissions::from_mode(0o644)).unwrap();

    let error = SqliteStore::open_encrypted(&place.database_in_dir(), &place.keys()).err().unwrap();

    assert!(error.0.contains("chmod 600"), "{}", error.0);
    assert!(!place.database().exists());
}

#[test]
fn a_development_database_stays_plain() {
    let place = Place::new();
    let path = place.database_in_dir();
    {
        let store = SqliteStore::open(&path).unwrap();
        FactStore::save(&store, &fact()).unwrap();
    }

    assert!(is_plain(&place.bytes()));
    assert!(plain_sqlite_reads(&path));
}

#[test]
fn a_key_round_trips_as_hex_and_never_prints() {
    let key = DatabaseKey::generate().unwrap();
    assert_eq!(DatabaseKey::from_hex(&key.to_hex()).unwrap(), key);
    assert_ne!(DatabaseKey::generate().unwrap(), key);
    assert!(!format!("{key:?}").contains(&key.to_hex()));
    assert!(DatabaseKey::from_hex("zz").is_err());
}

#[test]
fn a_suggestion_in_an_encrypted_database_leaves_no_plain_text() {
    use pa_application::port::outbound::SuggestionStore;
    use pa_domain::model::RoundId;
    use pa_domain::round::{KeptSuggestion, RefKind, SuggestionKind, SuggestionRef};

    let place = Place::new();
    let saved = KeptSuggestion {
        kind: SuggestionKind::NextStep,
        title: "Move the spare key from the flowerpot".into(),
        body: "Somewhere safer.".into(),
        rationale: "The note says it is under the flowerpot.".into(),
        refs: vec![SuggestionRef { kind: RefKind::Note, path: "Home/Flowerpot.md".into(), text: None }],
    }
    .into_suggestion(RoundId::mint(), "2026-01-01T00:00:00Z".parse().unwrap());
    {
        let store = SqliteStore::open_encrypted(&place.database_in_dir(), &place.keys()).unwrap();
        SuggestionStore::save(&store, &saved).unwrap();
    }

    assert!(!contains(&place.bytes(), b"lowerpot"));
    let store = SqliteStore::open_encrypted(&place.database(), &place.keys()).unwrap();
    assert_eq!(SuggestionStore::find(&store, saved.id).unwrap(), Some(saved));
}
