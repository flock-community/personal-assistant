# The user's own database is encrypted with SQLCipher and its key is kept apart from it

Amends ADR 0006 and ADR 0027.

## Context

- The user's own assistant (`make assistant`) keeps every Fact, Message, embedding, Disclosure and Notebook page
  source in one SQLite file in `~/.local/share/personal-assistant/`. `make backend` keeps development data in `dev.db`
  at the repository root and listens on 8090. The two are separate files on separate ports.
- The file is plain SQLite. Any process with the user's permissions can read it: a coding agent's shell commands, a
  backup tool, a sync client, or anyone who copies the data folder. FileVault protects the disk only while the laptop
  is off.
- The threat model lists encryption at rest as not yet claimed. It names the store port as the place where the
  change happens.
- The store needs FTS5 for keyword Recall (ADR 0017) and sqlite-vec for vector Recall (ADR 0006). The Rust backend
  compiles SQLite and sqlite-vec into its binary (ADR 0027). sqlite-vec registers as an auto extension and calls only
  the public SQLite API.
- `secure_delete` zeroes freed pages so an erased Fact leaves no bytes in the file (threat model requirement 6).
- rusqlite has a `bundled-sqlcipher` feature. It compiles SQLCipher, a fork of SQLite with page-level AES-256
  encryption, in place of SQLite. On macOS SQLCipher uses CommonCrypto. On Linux it links the system `libcrypto`.
  Without a key, SQLCipher reads and writes plain SQLite files.
- The desk machine is a Mac (ADR 0005, ADR 0029). The macOS Keychain stores a secret per user, encrypted with the
  login password. It lets the application that created an item read it without a prompt and asks the user before any
  other program reads it. The backend binary is built from the checkout and is not signed with a Developer ID.
- A user who updated from a version before this decision has a plain database in the data folder.

## Decision

The user's own database is a SQLCipher database. Its key is 32 random bytes, used as a raw key without key
derivation. On macOS the key is a generic password in the login Keychain (service
`community.flock.personal-assistant`, account `database-key`). On other platforms it is a file that only the user can
read, in `~/.config/personal-assistant/`, outside the data folder. `database.encryption` (`off`, `keychain` or
`key-file`) selects the source. `make assistant` turns it on. The default is `off`, so `dev.db`, the tests and the
evaluation harness use plain SQLite files. At start, the store encrypts a plain database that it finds at the
configured path with `sqlcipher_export`, checks the copy, and replaces the plain file with it.

## Why

- Every artefact in the file is Personal Data. Page-level encryption covers rows, the FTS5 index, the embeddings, the
  free pages and the journal in one place. The erase path of ADR 0001 does not change.
- SQLCipher is SQLite with a codec. FTS5, `secure_delete`, the migrations of ADR 0016 and the sqlite-vec auto
  extension work as before. One build serves the encrypted database and the plain `dev.db`.
- With the key in the Keychain, a copy of the data folder, a backup of it or a read of the file by a coding agent
  shows only cipher text. A program other than the backend that asks the Keychain for the key causes a prompt that
  the user sees.
- A raw key opens the database without PBKDF2 at each start. The key is random, so key derivation adds no strength.
- The store migrates the plain database itself. The user does nothing and no plain copy stays in the data folder.
- `dev.db` stays plain, so a developer can open it with the `sqlite3` tool and a test can read its file.

## Considered options

- **FileVault only.** Rejected. It protects a laptop that is off. It does nothing against a process of the user, a
  backup or a sync of the data folder, which are the cases left open.
- **Application-level encryption of selected columns.** Rejected. FTS5 and sqlite-vec index plain values, so the index
  would hold what the column hides. It also creates a second tier of data, which the threat model forbids.
- **The key in an environment variable that the Makefile sets.** Rejected. The key would be in `.env` or the shell
  history, and in the environment of every process the backend starts.
- **A passphrase that the user types at each start.** Rejected. The backend starts from the desktop app and wakes
  with the laptop (ADR 0011). The Keychain already unlocks with the login.
- **Secret Service on Linux.** Not now. It needs D-Bus and a running keyring daemon. The Linux machine runs without a
  desktop session in some setups. The key file works there.
- **`bundled-sqlcipher-vendored-openssl`.** Rejected for now. macOS uses CommonCrypto and needs no OpenSSL. Linux
  machines and CI already have `libcrypto`. The vendored build compiles OpenSSL from source on each clean build.

## Consequences

- The key is the only way to open the database. If the user loses the Keychain item or the key file, the data is
  lost. The README tells the user how to save a copy of the key. The store never creates a new key when it finds an
  encrypted database: it stops with a message that names the source it looked in.
- A Time Machine backup holds the database and the login Keychain. A restore to the same user account opens it. A
  restore to a new account needs the saved copy of the key.
- The backend binary is rebuilt by `make assistant` and `make desktop-update`. Its code signature changes with each
  build, so macOS asks once after each build whether the new binary may read the key. The user answers "Always Allow".
  The status view of the desktop app says what the password unlocks while the backend starts. A new Keychain item has a
  label that says the same, which macOS shows in its question. An item from an earlier version keeps its old label: a
  change to it can cause a second question.
- A coding agent can still run a program that the user lets read the key, or call the API on 8080. The encryption
  removes the plain file from its path. It does not make the agent an outsider. The threat model keeps that adversary
  as mitigated.
- With `key-file`, the key and the database are both readable by the user's processes. Encryption then protects a copy
  of the data folder only, not a read by an agent on the same machine.
- The migration leaves the blocks of the old plain file on the disk until the file system reuses them. On an SSD with
  APFS no program can overwrite them reliably. FileVault covers them.
- The SQLCipher build keeps temporary tables and indices in memory (`SQLITE_TEMP_STORE=2`), so no plain temporary file
  is written next to the database.
- A database opened with `encryption = "off"` that is not a plain SQLite file stops the start with a message. `make
  backend` therefore cannot open the user's own database by accident.
- A Linux build needs the `libcrypto` development files (`libssl-dev` on Debian and Ubuntu).
- The `sqlite3` tool cannot open the user's database. The `sqlcipher` tool with the key can.
- We open this decision again when the assistant runs on a machine the user does not own, when the Linux machine
  holds the user's own data, or when the backend is signed with a Developer ID.
