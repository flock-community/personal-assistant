# An Extension keeps its own key-value storage in the database and every value is secret

Amends ADR 0046.
Amended by ADR 0069: the storage is for each Feature; a task Extension's token is entered on the Features page.

Amended by ADR 0089: the storage of Gmail can hold an address and an app password.
Amended by ADR 0088: the storage of Gmail also holds a client id and a client secret.
Amended by ADR 0093: an Extension can keep the account its token is for, which is shown to the user again.

## Context

- The Todoist Extension (ADR 0046) takes its token from the environment variable `TODOIST_API_TOKEN`, read once at
  start. The user sets it by editing a file and starting the backend again. Each Extension would name its own variable.
- The user asked to keep the token in the database. They also asked for storage of its own for each Extension, as a
  key-value store, with the data treated as secret if possible.
- The database is encrypted at rest (ADR 0030).
- The backend has no authentication. It listens on the local machine, and the client reaches it over HTTP.
- Erase Everything leaves what the user set up, such as the chosen projects and the standing answer to the connect
  dialog (ADR 0041).

## Decision

Each Extension has storage of its own in the database: keys and values, both text. The core gives an Extension a
handle that is bound to the Extension's id when the handle is made, so an Extension has no operation that names another
Extension's rows. The handle can get a value, set one (it replaces the value under the key) and remove one. It cannot
list keys.

Every value is secret. No HTTP route returns a value. No log line, error text, Disclosure, audit export or `Debug`
output contains a value. At rest the values are covered by the database encryption (ADR 0030), and nothing more is
added.

The token for a Connector is kept in this storage under the key `token`. The key is part of the contract for Tasks. The
Todoist Extension is built once at start and reads the token from its storage on each request. With no token stored it
answers that its credentials are refused, and the core reads, sends and stores nothing for that Extension, as it did
with no environment variable. The environment variable is removed.

The user enters the token in Settings. `PUT /sync/{extension}/token` stores it and `DELETE /sync/{extension}/token`
removes it. Both answer the view of the Extension, which says only whether a token is stored. Both are refused while
the Extension is connected, because a different token can be a different account and the links would then point at the
wrong tasks. A blank token is refused. Disconnecting keeps the token. Erase Everything keeps the storage, as it keeps
the chosen projects.

## Why

- The user can set, replace and remove the token in the client, with no file to edit and no restart.
- One storage serves every Extension. A later Extension keeps its own token, or other state, in the same way.
- The database holds the user's other private data and is already encrypted. The token gets the same cover.
- A handle bound to one id makes the isolation a property of the type, not a rule each Extension must follow.

## Considered options

- **Environment variable.** Rejected. A change needs a file edit and a restart. Each Extension names a different
  variable.
- **macOS Keychain.** Rejected. The backend also runs where there is no Keychain, and the database is already
  encrypted.
- **A typed table for each Extension.** Rejected. Every Extension would need a migration and a store for a few text
  values.

## Consequences

- With `PA_DB_ENCRYPTION=off` the token is stored as plain text in the database file.
- The backend has no authentication. A local program that can reach the API can replace or remove the token while the
  Extension is not connected. It cannot read the token, because no route returns one.
- While the Extension is connected, a token can be entered when none is stored (for example after the environment
  variable was removed). A stored token cannot be replaced or removed until the user disconnects.
- A failed read of the storage counts as a failed send attempt for a change waiting to be sent.
- The token is read on each request. A Sync that is under way when the user disconnects and stores another token
  sends its remaining requests with the new token.
- Erase Everything keeps the token. The user removes it in Settings.
- The values have no size limit and no type. An Extension that needs more asks for it in a later decision.
- A key-value store of this kind is not a place for Personal Data. An Extension that needs to keep Personal Data
  must be reconsidered under ADR 0041.
