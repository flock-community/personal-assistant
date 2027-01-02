//! SQLite persistence for every store port: one file, one connection, the schema of the Flyway migrations, FTS5 for
//! keyword Recall and sqlite-vec for vector Recall (ADR 0006, ADR 0016, ADR 0017). The user's own database is
//! encrypted with SQLCipher (ADR 0030).

mod approvals;
mod assistant;
mod attachments;
mod blocked;
mod calendars;
mod codec;
mod delegations;
mod encryption;
mod extension_storage;
mod facts;
mod fts;
mod harness;
mod mail_assist;
mod mail_inbox_runs;
mod matters;
mod migrations;
mod modes;
mod pages;
mod personal_data;
mod relations;
mod rounds;
mod sessions;
mod summaries;
mod sync;
mod tasks;
mod threads;
mod vault;

use std::cell::RefCell;
use std::path::Path;
use std::sync::{Arc, Once};

use pa_application::port::outbound::{StoreError, Transactions};
use parking_lot::ReentrantMutex;
use rusqlite::Connection;

#[cfg(target_os = "macos")]
pub use encryption::Keychain;
pub use encryption::{DatabaseKey, KeyFile, KeyStore};
pub use fts::to_fts_match_query;

/// Every store port over one SQLite connection. A transaction holds the connection for its thread, so the stores it
/// calls join it; any other caller waits until it ends.
#[derive(Clone)]
pub struct SqliteStore {
    connection: Arc<ReentrantMutex<RefCell<Connection>>>,
}

impl SqliteStore {
    /// A plain database, for development, tests and evaluations. Refuses a file that is not plain SQLite.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        register_sqlite_vec();
        encryption::ensure_plain(path)?;
        Self::configure(Connection::open(path).map_err(failed("open the database"))?)
    }

    /// The user's own database, encrypted with the key in `keys`. A plain database at `path` is encrypted first.
    pub fn open_encrypted(path: &Path, keys: &dyn KeyStore) -> Result<Self, StoreError> {
        register_sqlite_vec();
        Self::configure(encryption::open(path, keys)?)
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
        fts::register_stem_functions(&connection).map_err(failed("register the stem functions"))?;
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
