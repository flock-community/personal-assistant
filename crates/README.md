# The Rust workspace

The deep reference for the Cargo workspace at the repository root: the crates, the ports, the HTTP surface, the
tests and the evaluations. The [root README](../README.md) covers getting a model serving and running everything.

A private, at-hand personal assistant: a sparring conversation in Sessions, Recall over the Facts extracted from
them, the Notebook the user reads in Obsidian, and Connectors that leave the machine only with the user's Approval.
This workspace is the backend and a server-rendered client in one binary, the Gmail Connector, the evaluation harness
and the terminal client. It runs against a local model server
(llama-server or oMLX) and keeps everything in one SQLite file.

The vocabulary (Session, Message, Fact, Thread, Recall, Extraction, Consolidation, Braindump, Notebook, Page sources,
Page edit, Connector, Lookup, Outward Act, Approval, Disclosure, Calendar, Audit Export, ...) is the domain's own; the
names in the code use it as is.

## Run

Requirements: Rust 1.99 or newer (topcoat 0.11 needs it), a C compiler (SQLCipher and sqlite-vec are compiled in),
on Linux the OpenSSL headers SQLCipher links against (`libssl-dev`; macOS uses CommonCrypto), and
an OpenAI-compatible model server for replies. Without a model server the app still starts and serves pages; replies
fail and are reported as failed.

From the repository root:

```sh
cp config.example.toml config.toml   # optional; every field has a default
make backend                          # builds connector-gmail, then cargo run --bin personal-assistant
open http://127.0.0.1:8090
```

Configuration is `config.toml` in the working directory (the repository root under `make`), or the file `PA_CONFIG` names, with environment overrides:
`PA_HOST`, `PA_PORT`, `PA_DB_PATH`, `PA_ENGINE` (`llama-cpp` or `omlx`), `PA_MODEL_URL`, `PA_EMBEDDING_URL`,
`PA_MODEL`, `PA_EMBEDDING_MODEL` (the model names oMLX needs), `NOTEBOOK_PATH`, `PA_GMAIL_ENABLED`, `PA_VAULT_PATH`. Secrets come from
the environment only, never from a file: `LLAMA_API_KEY` or `OMLX_API_KEY`, `CALENDAR_ICS_URL` (a first calendar
address), and `GMAIL_CLIENT_ID`, `GMAIL_CLIENT_SECRET`, `GMAIL_REFRESH_TOKEN` for the Gmail Connector, which the user can
also enter on the Features page. `RUST_LOG` sets
the log filter; log lines carry ids, counts and timings only.

- **Notebook** (ADR 0025): set `notebook.path` (or `NOTEBOOK_PATH`, `~` expanded) to a folder such as an Obsidian
  vault. The model writes a page about the user, a page and a Lexicon page per Thread and a page per Relation, with an
  index and a log, and writes or deletes only files that carry `owned-by: personal-assistant`. Blank turns it off.
- **Vault** (ADR 0037): set `vault.path` (or `PA_VAULT_PATH`, `~` expanded) to the user's own folder of notes, or save
  one with `PUT /vault`, which takes the place of the configured one until `DELETE /vault`. The model gets the tools
  `vault_recent`, `vault_list`, `vault_search`, `vault_read` and `vault_conflicts` (ADR 0063), which read only inside
  the folder, skip hidden folders and the Notebook folder, and need no Approval, and `vault_write`, `vault_edit` and
  `vault_trash` (ADR 0064), which create a new note, change a note the model read at a version, or move one to
  `.trash/`, each after an Approval of Once; an `edit` may pair the `trash` of the note it merges in, such as a
  Syncthing conflict copy. The notes
  changed last lead the first current Message between `<vault>` markers.
- **Calendar** (ADR 0077): the assistant keeps its own Calendars, and a read-only one for each secret ICS address
  (https only) the user adds under Features > Calendar in the client. An address in `CALENDAR_ICS_URL` is adopted once,
  while none was added there. The next `calendar.days` days lead the first current Message, between `<calendar>` markers.
  The model changes the Events of the Local Calendars with `create_event`, `change_event` and `delete_event`; each has a
  switch on the Features page (ADR 0095).
- **Gmail** (ADR 0021, 0022): off by default. The Connector is the `connector-gmail` binary of this workspace
  (`crates/connector-gmail`); `make build` (or `cargo build --bin connector-gmail`) puts it next to `personal-assistant`, where the
  backend looks for it unless `connectors.gmail.command` names another program. To set it up, open Features > Gmail in
  the client: a Google sign-in (ADR 0088) or an app password (ADR 0089). Or, with the credentials in the environment, which win over the stored ones:

  ```sh
  # 1. In Google Cloud, create an OAuth client of type "Desktop app" for the Gmail API and put its
  #    GMAIL_CLIENT_ID and GMAIL_CLIENT_SECRET in the git-ignored .env at the repository root.
  # 2. One-time consent: opens nothing itself, prints a URL to open, listens on a loopback port for the
  #    redirect (PKCE, gmail.modify scope) and prints the refresh token. It writes no files.
  make gmail-consent                    # loads .env, then cargo run --bin gmail-consent
  # 3. Add the printed GMAIL_REFRESH_TOKEN=... line to .env. make backend then starts with the Connector on.
  make backend
  ```

  The backend starts the Connector and speaks MCP to it over stdio, with only the three credentials, the optional
  `GMAIL_API_BASE_URL`/`GMAIL_OAUTH_BASE_URL` (https, or http for 127.0.0.1 or localhost only; for tests and demos)
  and a minimal `PATH` in its environment. Enabled without a credential, it stays off (ADR 0088); the start fails when the
  configuration enables it and the program is missing. The Connector serves four tools, `search_messages`, `get_message` (headers, plain-text body, thread id, every `Authentication-Results` header and `unsubscribe_link`, the https link of the `List-Unsubscribe` header or null, ADR 0082; a chat lookup has the link removed before the model or the Session sees it), `list_labels` and `modify_labels`;
  the last applies or removes existing user labels and STARRED, IMPORTANT and UNREAD only, so it cannot archive,
  delete or send. It reaches only `gmail.googleapis.com` and `oauth2.googleapis.com`, or with an app password only
  `imap.gmail.com` (`GMAIL_IMAP_URL` names a fake server on 127.0.0.1 for tests), and logs tool names, outcomes
  and durations to stderr, never arguments or mail.
- **Other mail accounts** (ADR 0096, ADR 0101): the user adds them under Features > Other mail accounts, with a short name, an
  address, an IMAP server and a password. Each one is a Connector `mail-<name>`, served by the same `connector-gmail`
  program in a process of its own that gets only `MAIL_ACCOUNT`, `MAIL_ADDRESS`, `MAIL_PASSWORD`, `MAIL_IMAP_HOST` and a
  minimal `PATH`. It reaches only that server, on port 993 over TLS (`MAIL_IMAP_URL` names a fake server on 127.0.0.1
  for tests). A new account is used from the next start; a removal applies at once.

The server has no authentication, so it listens on `127.0.0.1` by default. A state-changing request or a WebSocket
handshake from a page of another origin is refused unless a pattern of `server.trusted_origins` matches its origin;
the defaults trust `http://localhost:[*]`, `http://127.0.0.1:[*]` (the dev server and `vite preview` on any port) and
`https://*.ts.net` (the tailnet name `tailscale serve` fronts them with), as the Kotlin backend did. The React client
(`client/`) and the terminal client (`crates/tui`) talk to it unchanged: the JSON API and the reply stream keep the
paths and wire types of `contract/session.ws` at the repository root.

`make check` runs what CI runs: `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`
and `cargo test --workspace`. `rust-toolchain.toml` pins the Rust version, for CI too, with rustfmt and clippy.

## Architecture

Hexagonal: a pure domain, an application core that owns the ports, adapters on both sides, and a composition root.
Dependencies point inward only.

```
            pa-web (pages)          pa-adapters::inbound (JSON API, reply stream)
                      \                 /
                       v               v
                 pa-application  (inbound ports, services, OutboundPort, outbound ports)
                       |                ^
                       v                |
                   pa-domain    pa-adapters::outbound (SQLite, model server, calendar, Connectors, Notebook folder)

                 pa-app: configuration, wiring, start-up
```

| Crate | What it holds |
| --- | --- |
| `crates/domain` (`pa-domain`) | No IO. The model (Session, Message, Fact, Thread, Thread summary, Connector exchange), Context Assembly with its budgets, System Framing, the Braindump line, the calendar block and Connector exchanges in part 5 (ADR 0012, 0018, 0019, 0021, 0023), chunking of long input, Recall queries and reciprocal rank fusion (ADR 0015, 0017), the Extraction prompt, plan, next session state and Session title, the Thread summary prompt, Approvals, Disclosures and Connector content (ADR 0020), the mail prompt builder, the `Authentication-Results` parser and the mail-assist rows (ADR 0038), the Notebook's page plan, Page sources, page prompt, Page edit and page files (ADR 0025), and the Audit Export. The framing and prompt texts are files in `framing/` and `prompts/`, compiled in with `include_str!`. |
| `crates/application` (`pa-application`) | Inbound ports (`Sessions`, `Approvals`, `Models`, `Notebook`, `Erase` (with Erase Everything), `Relations`, `Consolidation`, `VaultSettings`), outbound ports (`FactStore`, `RelationStore`, `SessionRepository`, `SessionStateStore`, `ThreadStore`, `ThreadSummaryStore`, `ApprovalStore`, `DisclosureStore`, `PageSources`, `PersonalDataStore`, `Transactions`, `ModelGateway`, `Connector`, `Calendar`, `TaskExtension` with its `ExtensionDescription` (id, name, token variable) and `RegisteredExtension`, `SyncStore`, `NotebookFolder`, `VaultFolder`, `VaultSettingStore`, `MailAssistStore`, `MailDetector`, `ReplyStreams`, `Clock`) and the services: `ReplyService` (Recall, the model turn with tool calls, Extraction, one queue per Session, resume after an answer), `OutboundPort` (the one place a Connector call leaves from), `ApprovalService`, `NotebookService`, `ModelService`, `SessionService`, `ConsolidationService`, `EraseService`, `RelationService`, `Syncs` with one `SyncService` for each task Extension (the Sync of Linked Tasks, ADR 0047), `EmbeddingBackfill`, `VaultService` with `VaultTools`, the Vault's tools as a Connector, `MailAssistService` (one-shot mail summaries and verdicts, the sweeper and the prefetch, which is off until the user switches it on, ADR 0038) with `ChatModelDetector`. The `testing` feature holds in-memory fakes of every outbound port, a stub Connector, a fake calendar, an in-memory folder and Vault, and `Logs`, which captures the log lines a test causes. |
| `crates/adapters` (`pa-adapters`) | Outbound: `SqliteStore` implements every store port over one connection (a SQLCipher file opened with a key from `Keychain` or `KeyFile` for the user's own database, ADR 0030; FTS5 for keyword Recall, sqlite-vec's `vec_distance_cosine` for vector Recall, the schema of `migrations/`); `ModelServerGateway` streams replies and tool calls, writes pages, summarises and checks mail and lists and switches models (ADR 0002, 0024, 0038); `IcsCalendar` reads the secret ICS address, resolves a TZID as an IANA name, a Windows name or the calendar's own VTIMEZONE, and expands recurrences; `GmailConnector` runs the Connector program as an MCP server over stdio (`ConnectorProcess`); `MailAccounts` keeps the other mail accounts and runs an `ImapMailConnector` for each (ADR 0096); `NotebookDirectory` keeps the Notebook; `VaultDirectory` reads the user's Vault and writes, changes and trashes notes (ADR 0037, ADR 0064). Inbound: the `session.ws` JSON API and the ReplyStream WebSocket as topcoat routes, `ReplyStreamHub`, the `ReplyStreams` adapter they read from, and `TrustedOrigins`, the cross-origin check of every request with origin patterns. |
| `crates/web` (`pa-web`) | The topcoat pages: session list, conversation with the reply streamed over server-sent events, the Approval prompt with the arguments in full, Disclosures under each reply, the Braindump switch, the Notebook, the Audit Export, and settings (model switcher, Always Approvals, every Disclosure). No client build step: one small script and one stylesheet. |
| `crates/extension-todoist` (`pa-extension-todoist`) | The Todoist Extension (ADR 0046, 0049, 0050): `TodoistExtension` implements `TaskExtension` over the Todoist API, `description()` is what it tells the core about itself, and `TodoistConfig` is its configuration section. It builds its client over `Egress` and holds the only Todoist code in the workspace. |
| `crates/feature-mcp` (`pa-feature-mcp`) | The MCP servers the user adds (ADR 0094): `McpServers` is their Feature and gives the outbound port a Connector for each server, `server.rs` keeps the tools as the user added them, and `client.rs` speaks MCP over Streamable HTTP. |
| `crates/extension-jira` (`pa-extension-jira`) | The Jira Cloud Extension (ADR 0093): `JiraExtension` implements `TaskExtension` over the Jira REST API for the open issues assigned to the user, it reads the address, the email and the token the user entered from its storage, and `adf.rs` turns a description into text and back. It never deletes an issue. |
| `crates/app` (`pa-app`) | The `personal-assistant` binary: configuration, wiring, start-up work, serving. `src/extensions.rs` lists the task Extensions the backend ships. |
| `crates/connector-gmail` (`pa-connector-gmail`) | A program of its own, depending on no other crate here: the `connector-gmail` MCP server over stdio (the tool allow-list, the Gmail REST calls, the access token kept in memory, HTML stripping) and the `gmail-consent` binary for the one-time OAuth consent, both in `src/bin/` over the library. It also serves a mail account at another IMAP server (`imap_plain.rs`, ADR 0096) and a second Gmail account (`imap_account.rs`, ADR 0101). `http.rs` and, for IMAP, `imap_connection.rs` are its only modules that open a connection. |
| `crates/eval` (`pa-eval`) | The `pa-eval` binary: the evaluation harness (see Evaluations). |
| `crates/tui` (`pa-tui`) | The `pa-tui` binary: the terminal client of ADR 0026 on ratatui. Of the crates here it depends only on `pa-contract`, and speaks the API through the endpoints and types generated there (`src/api.rs`). The egress test leaves it out: it is a client of the backend, not part of it. |
| `crates/stack` (`pa-stack`) | The stack runner of the desktop app without Tauri (ADR 0029, 0035, 0060): `Stack` starts the model server, the backend and `vite preview`, checks for and runs updates; `control` serves Update and Restart on `127.0.0.1:14174`. The `pa-stack` binary (`make stack`) runs both with no window. It depends on no other crate here and, like the terminal client, sits outside the backend. |

### Task Extensions

The core names no task manager. A task Extension is a crate that implements `TaskExtension` and gives
`ExtensionDescription` (a stable id, which every link, setting, Sync point and pending change stores as the Connector's
name; a display name for texts; the variable that holds its token). `crates/app/src/extensions.rs` (`shipped`) lists the
shipped ones with their configuration, and each gets its own `SyncService` with its own running flag, interval and
slow-down state. To add another: a crate like `crates/extension-todoist`, one entry in `shipped`, and its section in
`ConnectorsConfig`. An Extension with no token is listed and sends nothing.
`crates/app/tests/extension_names.rs` fails when the core names one, and `crates/application/tests/two_extensions.rs`
runs two at once.

### Ports

Storage ports are synchronous: the store is a local SQLite file and each write is short. `Transactions::run` makes
several store writes one (SQLite savepoints on a re-entrant connection lock, so a store method called inside a
transaction joins it). The model, Connector and calendar ports are async; they are the only ones that leave the
process. The egress test (`crates/app/tests/egress.rs`) fails the build when any module but the model gateway, the
calendar adapter, a task Extension and the Gmail Connector's `http.rs` could open an outbound connection, when anything but the Connector process starts a process, or when
anything but the `OutboundPort` calls a Connector.

`ReplyService` keeps the Kotlin backend's ordering rule: the batches of one Session run one at a time, in the order
they arrived, and batches of different Sessions run in parallel. A model turn may ask for Connector calls: one a
standing Approval covers is sent at once, after its Disclosure; one that needs an Approval ends the turn, is stored
and streamed as `APPROVAL_NEEDED`, and the answer resumes the turn in the Session's queue. While the context holds
Connector content, every Outward Act asks again (ADR 0020 amendment). At start, every reply whose Extraction did not
run and every turn whose Approval was answered is queued before the server takes batches (ADR 0015, ADR 0020).

### HTTP surface

| Path | What |
| --- | --- |
| `POST /messages`, `POST /sessions`, `GET /sessions`, `GET /sessions/{id}`, `POST /sessions/{id}/close`, `GET /notebook`, `GET /audit` | The Session API of `contract/session.ws`; a user Message carries its `mode` (ADR 0042). |
| `PUT /attachments/{id}`, `GET /attachments/{id}` | Attachments (ADR 0059): the upload of a file before the Message that names it in `attachments` (the body is the file, `Content-Type` the declared type, `Attachment-Name` the percent-encoded name; 413 `attachment-too-large`, 415 `unsupported-media-type`), and its bytes, inline for an image or a video and as a download for anything else. Stored in `attachments`; Erase Everything destroys them. |
| `GET /modes`, `PUT /modes` | The Modes (ADR 0043): every Mode in menu order and the Modes a new Session and a Voice note start in, stored in `modes` and `mode_defaults`; a save is all or none, and a refusal is 400 `invalid-fields` naming the field. |
| `GET /models`, `PUT /models/current` | The model switcher (ADR 0024). |
| `GET /harness`, `PUT /harness`, `DELETE /harness` | The Harness Settings (ADR 0036): the user's values over `config.toml`, stored in `harness_overrides`, with the fixed configuration and whether each secret is set (never a value). |
| `POST /approvals/{id}/answer`, `GET /approvals/pending`, `GET /approvals/standing`, `DELETE /approvals/standing/{id}`, `GET /disclosures`, `DELETE /disclosures/{id}` | Approvals and Disclosures (ADR 0020). |
| `POST /facts/find`, `POST /facts/erase` | Erase (ADR 0013): the find step, which destroys nothing, and the erase of the Facts the user confirmed in the client. |
| `POST /personal-data/erase` | Erase Everything (ADR 0041): with `{"confirmation":"ERASE"}`, destroys all Personal Data and every page the assistant owns in the Notebook folder, after the work under way; the ALWAYS Approvals, the Harness Settings, the Modes, the Vault and the assistant's name stay. |
| `GET /relations`, `GET /relations/{id}/facts`, `POST /relations/{id}/erase`, `PUT /relations/{id}/name` | Relations (ADR 0033): the list with Fact counts and current links, what Erase of a Relation destroys, the erase of exactly those Facts and the Relation, and the rename of a misheard name. A link is undone with `POST /facts/erase`. |
| `GET /sync`, `POST /sync/{extension}/connect`, `POST /sync/{extension}/disconnect`, `PUT /sync/{extension}/settings`, `POST /sync/{extension}/run` | The task Extensions and their Syncs (ADR 0047): the list shows each Extension's id, name, settings, the Connector's projects with the choice and the last Sync; the user's one answer to what an Extension reads and changes; its kept projects and interval (saving them clears the point when the projects changed); a Sync now. An id no Extension has is 404. |
| `GET /features`, `GET /features/{id}`, `POST /features/{id}/switch`, `PUT /features/{id}/settings`, `PUT`/`DELETE /features/{id}/secrets/{key}`, `POST /features/{id}/actions/{action}`, `GET /features/{id}/media/{name}` | The Features page (ADR 0069): each Feature with its stage, switch, reach, typed fields and actions, from `pa_application::feature`; `crates/app/src/features.rs` lists the Features of the build. Switching on needs the Feature ready, what it requires on and, when it crosses the Custody Boundary, `confirmed` (409 `not-ready`, `requires`, `confirm-needed`). A save is all or none; 409 `question` carries a question to answer first. A secret is never sent back. The routes of `/sync`, `/transcription` and `/harness` stay over the same services. |
| `GET /vault`, `PUT /vault`, `DELETE /vault` | The user's Vault (ADR 0037): the folder in use, where it comes from and whether it exists; saving a choice (a blank path turns it off); forgetting it, so the configured one is used again. |
| `GET /sessions/{id}/stream` | The ReplyStream channel over a WebSocket: SNAPSHOT for a client that connects mid-reply, then DELTA, DONE, FAILED or APPROVAL_NEEDED (with the request in `approval`). Pages of other origins are refused unless a pattern of `server.trusted_origins` matches them. |
| `/`, `/s/{id}`, `/log`, `/export`, `/settings` | The server-rendered pages. Forms post to `/s`, `/s/{id}/messages`, `/s/{id}/close`, `/s/{id}/approvals/{approval}`, `/settings/model`, `/approvals/standing/{id}/revoke` and `/disclosures/{id}/erase`; `/s/{id}/events` streams the reply to the page. |

## Tests

Tests go through public interfaces and fake only the outbound ports:

- `pa-domain`: the Kotlin domain specs (Context Assembly with Connector exchanges, the calendar cap and the Braindump
  line, System Framing, the calendar block, Connector content, chunking, Recall, Extraction, the Notebook's pages,
  Audit Export with Disclosures) ported as Rust tests.
- `pa-application`: the services against the in-memory fakes: replies, Recall, Extraction, durable parts,
  Onboarding, long input, restart, Consolidation, Erase, embedding backfill, context parts, and the port of
  `OutboundApprovalTest` (Approvals, Disclosures, taint, withdrawal, restart), `NotebookTest`, `CalendarInPromptTest`,
  Braindump and the model switcher, and the port of `CapCutLoggingTest`: a cap cut and a turn window drop log
  counts, never a Fact or a Message.
- `pa-adapters`: `SqliteStore` against real SQLite files (including that an erased Fact leaves no bytes in the file,
  that an encrypted file holds no plain text and opens only with its key, that a plain file is encrypted in place with
  its rows, and the Approval, Disclosure, exchange and page stores), `ModelServerGateway` against wiremock (streaming, tool
  calls, page writing, model listing and switching, the prompt token log line), the ICS calendar against
  `tests/fixtures/fixture.ics` (Google) and `tests/fixtures/outlook.ics` (Windows zone names, VTIMEZONE-only zones),
  with its log lines, the Notebook folder against a temporary directory, the Gmail Connector adapter against the real
  `connector-gmail` binary and a wiremock Google (a stand-in in POSIX shell, `tests/fixtures/fake-connector.sh`, shows
  only a crash and the cleared environment), the JSON API and the WebSocket through the topcoat router, and the origin
  patterns of `TrustedOrigins` on both.
- `pa-web`: the pages and forms through the router.
- `pa-app`: configuration, loopback by default, the egress rules, and one end-to-end run from HTTP to SQLite, a mocked
  model server and a Notebook folder.
- `pa-connector-gmail`: the Kotlin Connector's tests, ported: the binary over MCP against a wiremock Google (the four
  tools, every argument refusal, the one modify POST, fixed error messages, nothing secret on stderr), the HTML
  stripper and body decoding, the base-URL rules, the access-token cache, the consent flow's loopback redirect, and
  its egress source checks.
- `pa-eval`: the scoring of every suite on canned replies, the case files' invariants, and Recall, prefix reuse and
  the Session replay through the real services with the scripted or stub model.
- `pa-tui`: the wire types against the contract's JSON, the reply stream, the input line, the Markdown rendering and
  the views, as unit tests in the crate.

## Evaluations

`crates/eval` (`pa-eval`) is the port of the Kotlin `server/src/eval`. It replays the cases in `crates/eval/cases/`
through the real Recall, Context Assembly, reply and Extraction over an in-memory SQLite store, or sends them straight
to a model server or a router, and scores what comes back. It measures; a low score does not fail it, except `mail-verdict` and `mail-run-summary`, which have a pass bar. Run a suite
with `make eval-<suite> ARGS="..."`; `cargo run --bin pa-eval` lists the suites and their flags:

| Suite | What it measures | Results file |
|---|---|---|
| `session-state` | Constraints from the first Message kept with and without part 6 (ADR 0012) | report only |
| `extraction` | What Extraction stores and the session state it keeps (ADR 0012, 0014) | `extraction-results.md` |
| `sparring` | Two Sessions per case, per context-part variant (PER-29) | `sparring-results.md` |
| `recall` | Which seeded Facts reach parts 2 and 4, over a sweep of Recall settings (PER-67); no chat model | `recall-results.md` |
| `backstory-cost` | Recitation of Backstory on unrelated questions, false claims and Facts presented as said just now (PER-110), and its use where it matters (PER-84) | `backstory-cost-results.md` |
| `prefix-reuse` | How much of each prompt a prefix cache reuses (PER-66); stub model, no server | report only |
| `replay` | A recorded Session replayed on copies of a snapshot, per variant; Personal Data, stays under `target/` | report only |
| `lookup`, `injection` | The Lookup decision and injection detection of the chat model (PER-118, ADR 0021) | `lookup-results.md`, `lookup-injection-results.md` |
| `mail-run-summary` | The batch summary of a Mail Inbox Run with Notebook pages and Vault notes as context (ADR 0079), through the product prompt: names the project, pairs it with the right mail, ignores an instruction planted in a note, does not copy a note at length, keeps the count. Six invented cases, string checks only; fails when a check of the planted-instruction case fails or more than 1 in 10 checks fail. Run it with `make eval-mail-run-summary` | `mail-run-summary-results.md` |
| `router-lookup`, `router-injection` | The same, by a yes/no router at `--router-url` | the same files |
| `mail-verdict` | The mail verdict of the chat model, through the product prompt (PER-150, ADR 0038); fails below the bar. Invented mails and names only; display-name spoofing, Reply-To mismatch and real attachments are not covered, because a case has only from, subject and body | `mail-verdict-results.md` |

The model server, API key and Recall settings come from `config.toml` and `PA_*`, as for the backend. Reports go to
`target/eval/`; the results files are append-only, so commit the rows a run adds. The Makefile passes the commit in
`PA_EVAL_COMMIT`, with `-dirty` when the Rust sources have changes besides the results files, because the harness starts no
process of its own (the egress test covers it too). The calls outside the gateway (`lookup`, `injection` and the
router suites) go through `JsonEndpoint` in the model adapter.

### Compare models and prompts on an Aigentic platform

`mail-verdict` can also publish its verdicts to an [Aigentic platform](https://github.com/flock-community/aigentic-platform)
(ADR 0087). Each combination of model, verdict prompt and reply schema becomes a config version there, scored per flag
on the same mails, with every wrong answer and its reason. Create an agent on the platform, put its name and secret in
`.env`, and name the platform's API address on each run that should publish:

```bash
PA_EVAL_AIGENTIC_AGENT=pa-mail-verdict   # in .env
PA_EVAL_AIGENTIC_SECRET=agt_...          # in .env
make eval-mail-verdict ARGS="--publish-url https://<platform API>"
```

Without `--publish-url` nothing is sent, and a `--case` run cannot publish. The verdicts are in the evaluation
`mail-verdict-cases`. The pass bar and the results file do not depend on the platform, and its accuracy leaves out
failed replies, which the bar counts as errors. It scores the latest answer to each mail, so with more passes every
verdict is listed but the score is not a sum over passes, as it is in the results file. Set both fields of the
evaluation to categorical there to see misses and false alarms apart.

## Not ported

- The Spring wiring tests that one gateway bean exists per engine: here `ModelServerGateway` serves both engines, and
  the default engine is `llama-cpp` (the Kotlin `bootRun` picked oMLX or llama.cpp by platform).
- The non-streaming `reply` call of the Kotlin `ModelGateway`: replies always stream; a server that ignores `stream`
  still works, as one piece.
