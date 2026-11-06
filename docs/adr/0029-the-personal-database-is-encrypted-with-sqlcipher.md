# The personal database can be encrypted with SQLCipher, in a Docker volume

## Context

- `make assistant` runs the user's own assistant with its database in `~/.local/share/personal-assistant/`, outside the
  checkout, and `make backend` uses `dev.db` for development. A coding agent working in the repository does not come
  across the user's data, but the file is plain SQLite: any process with the user's permissions can read it, an agent's
  shell commands included.
- The threat model made no claim of encryption at rest. It reported FileVault and required nothing.
- Other people want to run the assistant from a clone without a Rust toolchain or the Makefile.
- The model server needs the GPU and stays on the host (ADR 0005).
- Recall needs `sqlite-vec` and FTS5 in the same database (ADR 0017).

## Decision

`./install.sh` builds a Docker image from the checkout and runs the user's own assistant in it, as an alternative to
`make assistant`. Its database is in a Docker volume, and SQLCipher encrypts every page with a key derived from a
passphrase. The backend starts as a gate that serves only an unlock page until the passphrase opens the database.
The backend stops, and so locks, on the Lock button or after `database.idle_lock_minutes` without a request.
`personal-assistant import` encrypts a plain database into the volume, and `./install.sh` offers it when it finds the
database of `make assistant` or an older one in the checkout.

## Why

- The file in the volume is not readable without the passphrase, also to a process with the user's permissions.
- SQLCipher encrypts the file page by page under the existing SQLite connection. `sqlite-vec`, FTS5 and the
  migrations work as before. `rusqlite` compiles SQLCipher and OpenSSL in, so the image needs no system library.
- The passphrase goes to SQLCipher, which derives the key with PBKDF2-SHA512. The app stores no key and no hash.
- A plain database at the encrypted path is refused, so a missing passphrase is not taken for a wrong one.

## Considered options

- **A sealed file that the backend decrypts into memory or a temporary file.** Rejected. The Kotlin backend had it.
  It keeps the whole database in the clear while unlocked, and a crash can leave a plain copy behind.
- **Rely on FileVault or LUKS.** Rejected. Disk encryption protects a machine that is off. It does not stop a process
  of the same user, such as a coding agent, from reading the file.
- **Encrypt under `make assistant` as well.** Not now. The unlock page works there too (`PA_DB_ENCRYPTED=true`), but
  `make assistant` stays the simple path.

## Consequences

- There is no recovery for a lost passphrase. The setup page and `./install.sh` say so.
- Unlocked is a server state, not a session per browser. While it is unlocked, any process that reaches the loopback
  port can use the API, a coding agent on the same machine included. The idle lock limits how long that lasts.
- The React client has no unlock flow. The packaged app serves the server-rendered pages.
- The Notebook folder, the calendar and the Gmail Connector are not configured in the container yet.
- `personal-assistant import` leaves the plain file. The user deletes it, or lets `./install.sh` delete it.
- We open this decision again when the phone needs the data while the laptop is off, or when the Connectors move into
  the container.
