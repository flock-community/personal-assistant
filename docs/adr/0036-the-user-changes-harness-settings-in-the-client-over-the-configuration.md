# The user changes Harness Settings in the client over the configuration

Amends ADR 0024.
Amended by ADR 0068: the transcription of voice notes has Harness Settings, and the client starts its install.
Amended by ADR 0069: the Harness Settings of a Feature are changed on the Features page.
Amended by ADR 0088: Gmail turned on in the configuration without its credentials stays off and does not stop the start.

## Context

- The backend reads `config.toml` and the `PA_*` environment overrides at start. To change a Context Assembly budget,
  a Recall setting, a context part or the place, the user edits the file and restarts the backend.
- The user tunes these values by talking to the assistant and comparing replies. A restart for each change is slow,
  and it stops the reply stream.
- The services read most of these values on each turn: Context Assembly, Recall, the calendar block, the Onboarding
  length and System Framing. The model adapter sends `enable_thinking` with each request.
- Other values are fixed when the backend starts: the time zone of the calendar adapter and the Connectors.
- The server has no authentication. Every page of a trusted origin can call every route (`server.trusted_origins`).
- The user's own database is encrypted (ADR 0030). `.model` and `config.toml` are files that `make` and the user own.
- Secrets come from the environment or the Keychain only: the model server API key, the calendar address, the Gmail
  credentials and the database key.

## Decision

The client has a settings page, opened with a gear button in the header. It shows the Harness Settings by the
sections of `config.toml`, the configuration it cannot change, and whether each secret is set.

- **Storage.** The backend stores the user's values in the table `harness_overrides` of its database, one row for
  each value that differs from the configuration, by its key in `config.toml`. At start it lays the rows over the
  configuration and its environment overrides. A row that this version does not know, or that does not fit with the
  others, is left out and logged by key.
- **API.** `GET /harness` returns the saved values, the defaults, the keys that differ from the defaults, the keys
  that apply at a restart, the keys that wait for a restart, the fixed configuration and the secret status.
  `PUT /harness` sets the values it carries, all or none. `DELETE /harness` removes every row.
- **Live values.** The budgets of `[context]`, `[context.recall]`, `[context.parts]`, `[onboarding]`,
  `place.location`, `calendar.days` and `inference.enable_thinking` apply from the next turn. The services read them
  from one shared value on each use.
- **Values at restart.** `place.zone`, `connectors.gmail.enabled` and `connectors.web_search.enabled` apply at the next
  start. A Connector switched on in the client that cannot start, for lack of its credentials or its program, stays
  off and the start continues. A Connector switched on in `config.toml` still stops the start (ADR 0022).
- **Validation.** Each value has a range. Each budget must not exceed `context.window`, and the budgets must leave
  room for the current Message (ADR 0012). A refused save names the key and changes nothing.
- **Assistant name.** The page shows the assistant's name and changes it through `PUT /assistant/name` (ADR 0055).
  The name keeps its own store; it is not a Harness Setting.
- **Fixed values.** The client shows the inference engine, the model server and embedding server addresses, the model
  names at start, the Notebook folder and the SearXNG address, read-only. The `[server]` and `[database]` sections
  are not shown and cannot be changed.
- **Secrets.** For each secret the API sends its name, where it comes from and whether it is set. The composition
  root works out whether it is set; no value, part or length of a secret is sent. The database key is not read for
  this: it is set when the database is encrypted.

## Why

- The database is already the one store of the user's state, encrypted for the user's own install. A second file
  would need its own permissions, and the backend would write a file in the repository that the user also edits.
- Keys of `config.toml` are the names the user already knows from `config.example.toml`.
- A value that the services read on each use applies without a restart, as the model switcher does (ADR 0024).
- The server has no authentication. A page of a trusted origin must not move model traffic, search queries or the
  Notebook to another address, open the server to the network, or read a secret. So addresses, paths, the server and
  the database stay in the configuration, and a secret is shown only as set or not set.
- A value saved in the client must not stop the backend from starting, or the user cannot reach the client to undo it.

## Considered options

- **Write the values to `config.toml`.** Rejected. The file is the user's, with comments; the backend would rewrite
  it. On a checkout, the backend would write a file that `git` sees.
- **A settings file next to the database.** Rejected. It is a second file to encrypt and to keep apart from a coding
  agent, for a few rows.
- **Keep every change until a restart.** Rejected. Comparing replies is the reason for the page.
- **Make the model server address editable.** Rejected. It decides where the conversation is sent (ADR 0002, ADR
  0031).

## Consequences

- Each turn reads a copy of the settings. A change made during a reply applies from the next model call.
- A change to `place.location` changes System Framing, so the prefix cache of the model server misses once.
- The model switcher still holds its choice until a restart (ADR 0024). The model is not a Harness Setting.
- The terminal client and the server-rendered pages do not show the settings page.
- A new key in `config.toml` that the user should change in the client needs a row in the specs of
  `pa_application::harness` and a field of the contract's `HarnessSettings`.
- We open this decision again when the server gets authentication, or when a value that only a restart can apply
  should apply live.
