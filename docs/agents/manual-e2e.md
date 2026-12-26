# Manual end-to-end verification

How to drive the real backend through its HTTP API and inspect what actually landed in the store —
for changes an automated eval can't fully cover, such as the language a Statement gets written in.

## Never touch the user's own app

Port **18080** is the user's own assistant (`make assistant`), and **5173** and **8090** are the user's dev client and
backend. Never bind, request, or otherwise touch them, and never open the user's database
(`~/.local/share/personal-assistant/`, or any `personal-assistant.db`). Run your own backend on a
different port (e.g. 8099) against a throwaway SQLite file.

The oMLX model server on **port 8000** is shared and free to reuse — never start a second one, never
stop the user's.

## The model server needs an API key

The model server requires `Authorization: Bearer <key>`. Export `OMLX_API_KEY` (and `LLAMA_API_KEY`
on the llama.cpp desktop) in your shell before starting or talking to it — the backend reads it from
that environment variable, and nothing on disk holds it. Without it, calls to the model server fail
with 401 and Extraction and Recall degrade or fail.

## Local `main` is often stale

`git fetch origin` before creating the worktree, and branch it from `origin/main`, not local `main` — local `main`
lags behind merged PRs.

## A worktree needs the model choice

`.model` (the model choice `make serve` wrote) is not committed, so a fresh `git worktree add` does not carry it.
Copy it from the main checkout. sqlite-vec is compiled into the backend; there is no extension file to copy.

```bash
WT=<your worktree path>
cp "$(git worktree list --porcelain | sed -n '1s/^worktree //p')/.model" "$WT/.model"
```

## Start the backend on your own port and store

The backend is the Rust workspace at the repository root and reads its settings from `PA_*` environment variables
(see `config.example.toml`). Its default port is 8090, which collides with the user's dev backend, so set `PA_PORT` and
`PA_DB_PATH`. Point `PA_CONFIG` at the example file so a `config.toml` in the worktree cannot change the run.
On the Mac, name the engine and the model `make serve` chose. Build first, then run the binary in the background with
output to a log file; it never returns on its own:

```bash
DB=<scratch dir>/personal-assistant.db   # e.g. under your scratchpad, never in the repo
(cd "$WT" && CARGO_INCREMENTAL=0 cargo build --bin connector-gmail --bin personal-assistant)
(cd "$WT" && PA_CONFIG=config.example.toml PA_PORT=8099 PA_DB_PATH="$DB" \
  PA_ENGINE=omlx PA_MODEL="$(cat "$WT/.model")" PA_EMBEDDING_URL=http://127.0.0.1:8000 \
  PA_EMBEDDING_MODEL=Qwen3-Embedding-0.6B-8bit \
  ./target/debug/personal-assistant > <scratch dir>/backend.log 2>&1 &)
```

On the llama.cpp desktop, leave out the four engine and embedding variables: the defaults are `llama-cpp` on
`127.0.0.1:8000` with embeddings on `127.0.0.1:8001`. Confirm the backend is up before sending anything. It applies
the migrations on startup, so a successful response means the schema exists too:

```bash
until curl -sf -m 2 http://127.0.0.1:8099/sessions >/dev/null 2>&1; do sleep 2; done
```

The first build of a worktree takes a few minutes; later starts take seconds.

## Drive it with curl

`crates/adapters/tests/http_api.rs` shows every request shape against fake ports; the same shapes work
against the real server on your port.

Send a message (opens a session when `sessionId` is `null`; `messageId` must be a lowercase UUID):

```bash
curl -sS -X POST http://127.0.0.1:8099/messages -H 'Content-Type: application/json' -d '{
  "sessionId": null,
  "clientGroupRef": null,
  "messages": [{"role": "USER", "messageId": "'"$(uuidgen | tr A-Z a-z)"'", "authoredAt": "'"$(date -u +%Y-%m-%dT%H:%M:%SZ)"'", "text": "..."}]
}'
```

The response gives `sessionId`; reuse it (as a quoted string, not `null`) to keep sending into the
same session. Other endpoints: `GET /sessions/{id}` (messages, thread, title), `GET /sessions`
(list), `POST /sessions/{id}/close`, `GET /notebook`, `GET /audit`, and Erase: `POST /facts/find` with
`{"request": "what I said about Mary"}` lists matching Facts without erasing, `POST /facts/erase` with
`{"factIds": [...]}` destroys them. People: `GET /relations` lists Relations with Fact counts and links,
`GET /relations/{id}/facts` shows what erasing one destroys, `POST /relations/{id}/erase` with those
`{"factIds": [...]}` erases it (409 `relation-changed` if the list is stale), `PUT /relations/{id}/name`
with `{"name": "Alice"}` renames it, and a link is undone with `POST /facts/erase` on its `factId`.

## Wait for Extraction

The reply comes back synchronously in the `POST /messages` response's session; Extraction (which
writes Facts) runs afterwards in the background. Poll `GET /sessions/{id}` until the message count
you expect is there (the reply lands fast), then poll the store's `facts` table until the row count
you expect appears — budget roughly a minute per Message, though it's often much faster once the
model server is warm:

```bash
until [ "$(sqlite3 "$DB" 'SELECT COUNT(*) FROM facts;')" -gt "$N" ]; do sleep 5; done
```

## Query the store

```bash
sqlite3 -header -column "$DB" \
  "SELECT f.id, f.statement, f.part, t.name AS thread, f.provenance, f.message_id, f.valid_from
   FROM facts f LEFT JOIN threads t ON f.thread_id = t.id;"
```

Useful columns on `facts`:
- `statement` — the extracted text; check its language directly.
- `part` — `BACKSTORY`, `PREFERENCE`, `TERM`, or `NULL` for an ordinary thread-scoped Fact. BACKSTORY
  and PREFERENCE always carry `thread_id IS NULL` (join to `threads` to see NULL as no row, not an
  empty string — `typeof(thread_id)` shows `null` explicitly).
- `provenance` — `ASSERTED`, `INFERRED`, or `CONFIRMED`.
- `message_id` — the Message the Statement came from; join `messages` to see its text and `role`.
- `valid_from` / `valid_to` — epoch micros; `valid_to IS NULL` means still current.

## Clean up

Stop your backend (find it by the port, not by name: the user's own `personal-assistant` can be running):

```bash
kill "$(lsof -nP -iTCP:8099 -sTCP:LISTEN -t)"
```

Leave the user's apps (5173/8090/18080, 14173/14174 for the desktop app) and the model server (8000) untouched, and delete nothing from the repo except
your worktree's `target/` when you are done with it.

## The Todoist Extension against the real Todoist

`scripts/e2e-todoist.sh /path/to/token-file` creates a project at a scratch Todoist account (the file holds its API
token), starts the dev backend on a scratch database and a free port, connects through the HTTP API, keeps only that
project, and asserts that a create, a change, a completion, a delete, a sub-task, a repeating task and an archive at
Todoist arrive locally after one Sync. It removes the project at Todoist and stops the backend on every exit path.
It needs `curl`, `jq`, `python3`, `uuidgen` and `cargo`, starts with no model server, never uses port 18080 or 8090 and
never prints the token. Run it by hand when no other build runs in the checkout; no automated test calls it and CI does
not run it.
