//! The user's own database is a SQLCipher database whose key is kept apart from it (ADR 0030). A plain database at the
//! same path is encrypted in place when it is first opened with a key.

use std::fmt;
use std::fs;
use std::io::{ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};

use pa_application::port::outbound::StoreError;
use rusqlite::Connection;
#[cfg(target_os = "macos")]
use security_framework::passwords::{PasswordOptions, generic_password, set_generic_password_options};

use super::{failed, sqlite_kind};

const PLAIN_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// 32 random bytes that SQLCipher takes as a raw key, so an open skips key derivation.
#[derive(Clone, PartialEq, Eq)]
pub struct DatabaseKey([u8; 32]);

impl DatabaseKey {
    pub fn generate() -> Result<Self, StoreError> {
        let mut bytes = [0; 32];
        getrandom::fill(&mut bytes).map_err(|e| StoreError(format!("generate a database key: {e}")))?;
        Ok(Self(bytes))
    }

    pub fn from_hex(text: &str) -> Result<Self, StoreError> {
        let text = text.trim();
        let invalid = || StoreError("the stored database key is not 64 hexadecimal digits".into());
        if text.len() != 64 || !text.is_ascii() {
            return Err(invalid());
        }
        let mut bytes = [0; 32];
        for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
            let pair = std::str::from_utf8(pair).map_err(|_| invalid())?;
            *byte = u8::from_str_radix(pair, 16).map_err(|_| invalid())?;
        }
        Ok(Self(bytes))
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn sqlcipher(&self) -> String {
        format!("x'{}'", self.to_hex())
    }
}

impl fmt::Debug for DatabaseKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DatabaseKey(..)")
    }
}

/// Where the key of the user's own database is kept.
pub trait KeyStore {
    /// Names the place in an error message, never the key.
    fn describe(&self) -> String;
    fn load(&self) -> Result<Option<DatabaseKey>, StoreError>;
    fn save(&self, key: &DatabaseKey) -> Result<(), StoreError>;
}

/// The key as hexadecimal text in a file that only the user may read, for platforms without the Keychain.
pub struct KeyFile {
    path: PathBuf,
}

impl KeyFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl KeyStore for KeyFile {
    fn describe(&self) -> String {
        format!("the key file {}", self.path.display())
    }

    fn load(&self) -> Result<Option<DatabaseKey>, StoreError> {
        let mut file = match fs::File::open(&self.path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(StoreError(format!("read {}: {}", self.describe(), e.kind()))),
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode =
                file.metadata().map_err(|e| StoreError(format!("read {}: {}", self.describe(), e.kind())))?;
            if mode.permissions().mode() & 0o077 != 0 {
                return Err(StoreError(format!(
                    "{} can be read by other users; run chmod 600 on it",
                    self.describe()
                )));
            }
        }
        let mut text = String::new();
        file.read_to_string(&mut text)
            .map_err(|e| StoreError(format!("read {}: {}", self.describe(), e.kind())))?;
        DatabaseKey::from_hex(&text).map(Some)
    }

    fn save(&self, key: &DatabaseKey) -> Result<(), StoreError> {
        let error = |e: std::io::Error| StoreError(format!("write {}: {}", self.describe(), e.kind()));
        if let Some(parent) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(parent).map_err(error)?;
        }
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&self.path).map_err(error)?;
        file.write_all(format!("{}\n", key.to_hex()).as_bytes()).map_err(error)?;
        file.sync_all().map_err(error)
    }
}

/// The key as a generic password in the user's login Keychain. Only the binary that created the item reads it without
/// a prompt; a rebuilt binary asks the user once.
#[cfg(target_os = "macos")]
pub struct Keychain;

#[cfg(target_os = "macos")]
impl Keychain {
    const SERVICE: &str = "community.flock.personal-assistant";
    const ACCOUNT: &str = "database-key";
    /// macOS names the item by its label when it asks the user for their login password.
    const LABEL: &str = "Personal Assistant: the key to your saved conversations";
    const ITEM_NOT_FOUND: i32 = -25300;
}

#[cfg(target_os = "macos")]
impl KeyStore for Keychain {
    fn describe(&self) -> String {
        format!("the login Keychain (service {}, account {})", Self::SERVICE, Self::ACCOUNT)
    }

    fn load(&self) -> Result<Option<DatabaseKey>, StoreError> {
        tracing::info!(
            "reading the database key from the login Keychain; if macOS asks for your login password, it is to unlock your saved conversations"
        );
        match generic_password(PasswordOptions::new_generic_password(Self::SERVICE, Self::ACCOUNT)) {
            Ok(bytes) => {
                let text = String::from_utf8(bytes)
                    .map_err(|_| StoreError("the Keychain item is not a database key".into()))?;
                DatabaseKey::from_hex(&text).map(Some)
            }
            Err(e) if e.code() == Self::ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(StoreError(format!("read {}: OSStatus {}", self.describe(), e.code()))),
        }
    }

    fn save(&self, key: &DatabaseKey) -> Result<(), StoreError> {
        let mut options = PasswordOptions::new_generic_password(Self::SERVICE, Self::ACCOUNT);
        options.set_label(Self::LABEL);
        set_generic_password_options(key.to_hex().as_bytes(), options)
            .map_err(|e| StoreError(format!("write {}: OSStatus {}", self.describe(), e.code())))
    }
}

enum Contents {
    Missing,
    Plain,
    Encrypted,
}

fn contents(path: &Path) -> Result<Contents, StoreError> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Contents::Missing),
        Err(e) => return Err(StoreError(format!("read the database header: {}", e.kind()))),
    };
    let mut header = Vec::with_capacity(PLAIN_HEADER.len());
    file.take(PLAIN_HEADER.len() as u64)
        .read_to_end(&mut header)
        .map_err(|e| StoreError(format!("read the database header: {}", e.kind())))?;
    Ok(match header.as_slice() {
        [] => Contents::Missing,
        h if h == PLAIN_HEADER => Contents::Plain,
        _ => Contents::Encrypted,
    })
}

/// Refuses a file that is not plain SQLite, so a store without a key never writes into the user's encrypted database.
pub(super) fn ensure_plain(path: &Path) -> Result<(), StoreError> {
    match contents(path)? {
        Contents::Encrypted => Err(StoreError(format!(
            "{} is encrypted or is not a SQLite database; open it with database.encryption set (ADR 0030)",
            path.display()
        ))),
        Contents::Missing | Contents::Plain => Ok(()),
    }
}

/// Opens the database at `path` with the key in `keys`. A missing database gets the stored key or a new one, and a
/// plain one is encrypted first. A new key is saved before any data is encrypted with it.
pub(super) fn open(path: &Path, keys: &dyn KeyStore) -> Result<Connection, StoreError> {
    let key = match contents(path)? {
        Contents::Encrypted => keys.load()?.ok_or_else(|| {
            StoreError(format!(
                "{} is encrypted and {} holds no key; restore the key you saved (ADR 0030)",
                path.display(),
                keys.describe()
            ))
        })?,
        Contents::Missing => stored_or_new(keys)?,
        Contents::Plain => {
            let key = stored_or_new(keys)?;
            encrypt_in_place(path, &key)?;
            key
        }
    };
    open_with(path, &key).map_err(|e| StoreError(format!("{}: {}", keys.describe(), e.0)))
}

fn stored_or_new(keys: &dyn KeyStore) -> Result<DatabaseKey, StoreError> {
    if let Some(key) = keys.load()? {
        return Ok(key);
    }
    let key = DatabaseKey::generate()?;
    keys.save(&key)?;
    match keys.load()? {
        Some(stored) if stored == key => {
            tracing::info!("created a database key");
            Ok(key)
        }
        _ => Err(StoreError(format!("{} did not return the key just saved", keys.describe()))),
    }
}

fn open_with(path: &Path, key: &DatabaseKey) -> Result<Connection, StoreError> {
    let connection = Connection::open(path).map_err(failed("open the database"))?;
    // pragma_update prepares the statement, which reads the schema before the key is set; the key is hexadecimal only.
    connection
        .execute_batch(&format!("PRAGMA key = \"{}\"", key.sqlcipher()))
        .map_err(failed("set the database key"))?;
    connection
        .query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get::<_, i64>(0))
        .map_err(|e| StoreError(format!("the key does not open the database: {}", sqlite_kind(&e))))?;
    Ok(connection)
}

/// Writes an encrypted copy next to the plain file, checks it, and renames it over the plain file. Until the rename
/// the plain file is untouched, so a failure at any step leaves the database as it was.
fn encrypt_in_place(path: &Path, key: &DatabaseKey) -> Result<(), StoreError> {
    let staging = sibling(path, "encrypting");
    remove_if_present(&staging)?;
    let counts = {
        let plain = Connection::open(path).map_err(failed("open the plain database"))?;
        let counts = table_counts(&plain)?;
        plain
            .execute("ATTACH DATABASE ?1 AS encrypted KEY ?2", (staging.to_string_lossy(), key.sqlcipher()))
            .map_err(failed("attach the encrypted copy"))?;
        plain
            .query_row("SELECT sqlcipher_export('encrypted')", [], |_| Ok(()))
            .map_err(failed("export to the encrypted copy"))?;
        let version: i64 = plain
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(failed("read user_version"))?;
        plain
            .pragma_update(Some("encrypted"), "user_version", version)
            .map_err(failed("copy user_version"))?;
        plain.execute("DETACH DATABASE encrypted", []).map_err(failed("detach the encrypted copy"))?;
        counts
    };
    {
        let copy = open_with(&staging, key)?;
        let integrity: String = copy
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .map_err(failed("check the encrypted copy"))?;
        if integrity != "ok" || table_counts(&copy)? != counts {
            return Err(StoreError(
                "the encrypted copy does not match the plain database; it was left as is".into(),
            ));
        }
    }
    let io =
        |operation: &'static str| move |e: std::io::Error| StoreError(format!("{operation}: {}", e.kind()));
    fs::File::open(&staging).and_then(|f| f.sync_all()).map_err(io("flush the encrypted copy"))?;
    for suffix in ["journal", "wal", "shm"] {
        remove_if_present(&sibling(path, suffix))?;
    }
    fs::rename(&staging, path).map_err(io("replace the plain database"))?;
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::File::open(parent).and_then(|d| d.sync_all()).map_err(io("flush the data folder"))?;
    }
    tracing::info!(tables = counts.len(), "encrypted the plain database in place");
    Ok(())
}

fn table_counts(connection: &Connection) -> Result<Vec<(String, i64)>, StoreError> {
    let names: Vec<String> = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .and_then(|mut statement| statement.query_map([], |row| row.get(0))?.collect())
        .map_err(failed("list the tables"))?;
    names
        .into_iter()
        .map(|name| {
            let count = connection
                .query_row(&format!("SELECT count(*) FROM \"{}\"", name.replace('"', "\"\"")), [], |row| {
                    row.get(0)
                })
                .map_err(failed("count the rows of a table"))?;
            Ok((name, count))
        })
        .collect()
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!("-{suffix}"));
    PathBuf::from(name)
}

fn remove_if_present(path: &Path) -> Result<(), StoreError> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(StoreError(format!("remove {}: {}", path.display(), e.kind())))
        }
        _ => Ok(()),
    }
}
