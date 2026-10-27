# Personal assistant, Rust backend

A private, at-hand personal assistant: a sparring conversation in Sessions, Recall over the Facts extracted from
them, and the Notebook the user reads. This workspace is the backend and a server-rendered client in one binary. It
runs against a local model server (llama-server or oMLX) and keeps everything in one SQLite file.

The vocabulary (Session, Message, Fact, Thread, Recall, Extraction, Consolidation, Notebook, Audit Export, ...) is
the domain's own; the names in the code use it as is.

## Run

Requirements: Rust 1.99 or newer (topcoat 0.11 needs it), a C compiler (SQLite and sqlite-vec are compiled in), and
an OpenAI-compatible model server for replies. Without a model server the app still starts and serves pages; replies
fail and are reported as failed.

```sh
cp config.example.toml config.toml   # optional; every field has a default
make run                              # cargo run --bin personal-assistant
open http://127.0.0.1:8080
```

Configuration is `config.toml` in the working directory, or the file `PA_CONFIG` names, with environment overrides:
`PA_HOST`, `PA_PORT`, `PA_DB_PATH`, `PA_ENGINE` (`llama-cpp` or `omlx`), `PA_MODEL_URL`, `PA_EMBEDDING_URL`. API keys
come from the environment only: `LLAMA_API_KEY` or `OMLX_API_KEY`. `RUST_LOG` sets the log filter; log lines carry
ids, counts and timings only.

The server has no authentication, so it listens on `127.0.0.1` by default. The React client of the Kotlin backend
can talk to it unchanged: the JSON API and the reply stream keep the paths and wire types of `contract/session.ws`.

`make check` runs what CI should: `cargo fmt --check`, `cargo clippy --all-targets --all-features -D warnings` and
`cargo test --workspace`.

## Architecture

Hexagonal: a pure domain, an application core that owns the ports, adapters on both sides, and a composition root.
Dependencies point inward only.

```
            pa-web (pages)          pa-adapters::inbound (JSON API, reply stream)
                      \                 /
                       v               v
                 pa-application  (inbound ports, services, outbound ports)
                       |                ^
                       v                |
                   pa-domain    pa-adapters::outbound (SQLite, model server)

                 pa-app: configuration, wiring, start-up
```

| Crate | What it holds |
| --- | --- |
| `crates/domain` (`pa-domain`) | No IO. The model (Session, Message, Fact, Thread, Thread summary), Context Assembly with its budgets and System Framing (ADR 0012, 0018, 0019), chunking of long input, Recall queries and reciprocal rank fusion (ADR 0015, 0017), the Extraction prompt, plan, next session state and Session title, the Thread summary prompt, the Notebook's Session log and the Audit Export. The framing and prompt texts are files in `framing/` and `prompts/`, compiled in with `include_str!`. |
| `crates/application` (`pa-application`) | Inbound ports (`Sessions`, `Erase`, `Consolidation`), outbound ports (`FactStore`, `SessionRepository`, `SessionStateStore`, `ThreadStore`, `ThreadSummaryStore`, `Transactions`, `ModelGateway`, `ReplyStreams`, `Clock`) and the services: `ReplyService` (Recall, reply, Extraction, one queue per Session), `SessionService`, `ConsolidationService`, `EraseService`, `EmbeddingBackfill`. The `testing` feature holds in-memory fakes of every outbound port. |
| `crates/adapters` (`pa-adapters`) | Outbound: `SqliteStore` implements every store port over one connection (FTS5 for keyword Recall, sqlite-vec's `vec_distance_cosine` for vector Recall, the schema of `migrations/`), and `ModelServerGateway` is the one adapter that leaves the machine (ADR 0002, 0020). Inbound: the `session.ws` JSON API and the ReplyStream WebSocket as topcoat routes, and `ReplyStreamHub`, the `ReplyStreams` adapter they read from. |
| `crates/web` (`pa-web`) | The topcoat pages: session list, conversation with the reply streamed over server-sent events, Session log, Audit Export. No client build step: one small script and one stylesheet. |
| `crates/app` (`pa-app`) | The `personal-assistant` binary: configuration, wiring, start-up work, serving. |

### Ports

Storage ports are synchronous: the store is a local SQLite file and each write is short. `Transactions::run` makes
several store writes one (SQLite savepoints on a re-entrant connection lock, so a store method called inside a
transaction joins it). The model port is async; it is the only port that crosses a network, and the egress test
(`crates/app/tests/egress.rs`) fails the build when any other module could open an outbound connection.

`ReplyService` keeps the Kotlin backend's ordering rule: the batches of one Session run one at a time, in the order
they arrived, and batches of different Sessions run in parallel. At start, every reply whose Extraction did not run
is queued before the server takes batches (ADR 0015, Restart).

### HTTP surface

| Path | What |
| --- | --- |
| `POST /messages`, `POST /sessions`, `GET /sessions`, `GET /sessions/{id}`, `POST /sessions/{id}/close`, `GET /notebook`, `GET /audit` | The JSON API of `contract/session.ws`. |
| `GET /sessions/{id}/stream` | The ReplyStream channel over a WebSocket: SNAPSHOT for a client that connects mid-reply, then DELTA, DONE or FAILED. Pages of other origins are refused unless listed in `server.trusted_origins`. |
| `/`, `/s/{id}`, `/log`, `/export` | The server-rendered pages. Forms post to `/s`, `/s/{id}/messages` and `/s/{id}/close`; `/s/{id}/events` streams the reply to the page. |

## Tests

Tests go through public interfaces and fake only the outbound ports:

- `pa-domain`: the Kotlin domain specs (Context Assembly, System Framing, chunking, Recall, Extraction, Session log,
  Audit Export) ported as Rust tests.
- `pa-application`: the services against the in-memory fakes: replies, Recall, Extraction, durable parts,
  Onboarding, long input, restart, Consolidation, Erase, embedding backfill, context parts.
- `pa-adapters`: `SqliteStore` against real SQLite files (including that an erased Fact leaves no bytes in the file),
  `ModelServerGateway` against wiremock, the JSON API and the WebSocket through the topcoat router.
- `pa-web`: the pages and forms through the router.
- `pa-app`: configuration, loopback by default, the egress rule, and one end-to-end run from HTTP to SQLite and a
  mocked model server.

## Not ported

- The evaluation harness (`server/src/eval` in the Kotlin backend): it replays recorded cases against a live model.
- Wildcard trusted origins (`http://localhost:[*]`, `https://*.ts.net`): topcoat's origin policy matches exact
  origins, so they are listed one by one in `server.trusted_origins`.
- The non-streaming `reply` call of the Kotlin `ModelGateway`: replies always stream; a server that ignores `stream`
  still works, as one piece.
