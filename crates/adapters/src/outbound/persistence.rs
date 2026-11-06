//! SQLite persistence for every store port: one file, one connection, the schema of the Flyway migrations, FTS5 for
//! keyword Recall and sqlite-vec for vector Recall (ADR 0006, ADR 0016, ADR 0017).

mod approvals;
mod codec;
mod facts;
mod fts;
mod migrations;
mod pages;
mod sessions;
mod summaries;
mod threads;

use std::cell::RefCell;
use std::path::Path;
use std::sync::{Arc, Once};

use pa_application::port::outbound::{StoreError, Transactions};
use parking_lot::ReentrantMutex;
use rusqlite::Connection;

pub use fts::to_fts_match_query;

/// Every store port over one SQLite connection. A transaction holds the connection for its thread, so the stores it
/// calls join it; any other caller waits until it ends.
#[derive(Clone)]
pub struct SqliteStore {
    connection: Arc<ReentrantMutex<RefCell<Connection>>>,
}

/// Why an encrypted database did not open.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error("wrong passphrase")]
    WrongPassphrase,
    #[error("the database at this path is not encrypted")]
    NotEncrypted,
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// What every SQLite file starts with. An encrypted one does not, so its bytes say nothing about its content.
const PLAIN_HEADER: &[u8] = b"SQLite format 3\0";

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        register_sqlite_vec();
        Self::configure(Connection::open(path).map_err(failed("open the database"))?)
    }

    /// Opens the database under SQLCipher, which encrypts every page with a key derived from the passphrase; a new
    /// file is created encrypted. A wrong passphrase is only noticed on the first read, so this reads once.
    pub fn open_encrypted(path: &Path, passphrase: &str) -> Result<Self, OpenError> {
        if std::fs::File::open(path).is_ok_and(|mut file| {
            let mut head = [0u8; 16];
            std::io::Read::read_exact(&mut file, &mut head).is_ok() && head == *PLAIN_HEADER
        }) {
            return Err(OpenError::NotEncrypted);
        }
        register_sqlite_vec();
        let connection = Connection::open(path).map_err(failed("open the database"))?;
        // execute_batch, not pragma_update: the latter fails on an existing encrypted file. The key goes first.
        connection
            .execute_batch(&format!("PRAGMA key = '{}';", passphrase.replace('\'', "''")))
            .map_err(failed("key the database"))?;
        match connection.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get::<_, i64>(0)) {
            Ok(_) => Ok(Self::configure(connection)?),
            Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::NotADatabase => {
                Err(OpenError::WrongPassphrase)
            }
            Err(e) => Err(failed("read the database")(e).into()),
        }
    }

    /// Writes an encrypted copy of the plain database at `plain` to a new file at `encrypted`, keyed with the
    /// passphrase, and leaves `plain` as it was. The copy is migrated, so it opens with [`Self::open_encrypted`].
    pub fn import_plain(plain: &Path, encrypted: &Path, passphrase: &str) -> Result<(), StoreError> {
        if encrypted.exists() {
            return Err(StoreError(format!("{} exists already", encrypted.display())));
        }
        let mut head = [0u8; 16];
        let is_plain = std::fs::File::open(plain)
            .and_then(|mut file| std::io::Read::read_exact(&mut file, &mut head))
            .is_ok_and(|()| head == *PLAIN_HEADER);
        if !is_plain {
            return Err(StoreError(format!("{} is not a plain SQLite database", plain.display())));
        }
        register_sqlite_vec();
        // Not read-only: that would also make the attached copy read-only. Nothing here writes to `plain`.
        let connection = Connection::open(plain).map_err(failed("open the plain database"))?;
        let version: i64 = connection
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(failed("read the version"))?;
        connection
            .execute(
                "ATTACH DATABASE ?1 AS encrypted KEY ?2",
                rusqlite::params![encrypted.to_string_lossy(), passphrase],
            )
            .map_err(failed("create the encrypted database"))?;
        let exported = connection
            .query_row("SELECT sqlcipher_export('encrypted')", [], |_| Ok(()))
            .and_then(|()| connection.execute_batch(&format!("PRAGMA encrypted.user_version = {version};")))
            .and_then(|()| connection.execute_batch("DETACH DATABASE encrypted"));
        if let Err(e) = exported {
            drop(connection);
            let _ = std::fs::remove_file(encrypted);
            return Err(failed("copy into the encrypted database")(e));
        }
        drop(connection);
        Self::open_encrypted(encrypted, passphrase).map_err(|e| StoreError(e.to_string()))?;
        Ok(())
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        register_sqlite_vec();
        Self::configure(Connection::open_in_memory().map_err(failed("open the database"))?)
    }

    fn configure(mut connection: Connection) -> Result<Self, StoreError> {
        // secure_delete zeroes freed pages, so an erased Fact leaves no bytes in the file (threat model requirement 6).
        connection
            .execute_batch("PRAGMA secure_delete = ON; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")
            .map_err(failed("configure the database"))?;
        migrations::migrate(&mut connection)?;
        Ok(Self { connection: Arc::new(ReentrantMutex::new(RefCell::new(connection))) })
    }

    fn with<T>(&self, work: impl FnOnce(&mut Connection) -> rusqlite::Result<T>) -> Result<T, StoreError> {
        let guard = self.connection.lock();
        let mut connection = guard.borrow_mut();
        work(&mut connection).map_err(|e| StoreError(format!("sqlite: {}", sqlite_kind(&e))))
    }

    /// Runs `work` all or none, also when it is part of a larger transaction.
    fn atomic<T>(&self, work: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, StoreError> {
        self.with(|connection| {
            let savepoint = connection.savepoint()?;
            let value = work(&savepoint)?;
            savepoint.commit()?;
            Ok(value)
        })
    }
}

impl Transactions for SqliteStore {
    fn run(&self, work: &mut dyn FnMut() -> Result<(), StoreError>) -> Result<(), StoreError> {
        let _held = self.connection.lock();
        self.with(|c| c.execute_batch("SAVEPOINT transactions"))?;
        match work() {
            Ok(()) => self.with(|c| c.execute_batch("RELEASE transactions")),
            Err(e) => {
                self.with(|c| c.execute_batch("ROLLBACK TO transactions; RELEASE transactions"))?;
                Err(e)
            }
        }
    }
}

// A failure names the operation and SQLite's error code, never a value it was given (logging requirement 1).
fn sqlite_kind(error: &rusqlite::Error) -> String {
    match error {
        rusqlite::Error::SqliteFailure(code, _) => format!("{:?}", code.code),
        other => format!("{:?}", std::mem::discriminant(other)),
    }
}

fn failed(operation: &'static str) -> impl Fn(rusqlite::Error) -> StoreError {
    move |e| StoreError(format!("{operation}: {}", sqlite_kind(&e)))
}

/// Registers sqlite-vec with every connection this process opens; its `vec_distance_cosine` ranks vector Recall.
fn register_sqlite_vec() {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        // SAFETY: sqlite3_vec_init has the signature of an SQLite extension entry point; the crate declares it
        // without arguments, so it is cast to the type sqlite3_auto_extension takes, as sqlite-vec documents.
        unsafe {
            type EntryPoint = unsafe extern "C" fn(
                *mut rusqlite::ffi::sqlite3,
                *mut *mut std::os::raw::c_char,
                *const rusqlite::ffi::sqlite3_api_routines,
            ) -> std::os::raw::c_int;
            let entry: EntryPoint = std::mem::transmute(sqlite_vec::sqlite3_vec_init as *const ());
            rusqlite::ffi::sqlite3_auto_extension(Some(entry));
        }
    });
}
