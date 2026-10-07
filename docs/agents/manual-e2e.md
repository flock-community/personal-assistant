# Manual end-to-end verification

How to drive the real backend through its HTTP API and inspect what actually landed in the store —
for changes an automated eval can't fully cover, such as the language a Statement gets written in.

## Never touch the user's own app

Ports **5173** and **8080** are the user's own running app (client and backend). Never bind, request,
or otherwise touch them, and never write to the user's real Fact store. Run your own backend on a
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

## A worktree needs two gitignored files

`vendor/sqlite-vec/darwin-arm64/vec0.dylib` (the sqlite-vec extension) and `.model` (the model choice
`make serve` wrote) are both gitignored, so a fresh `git worktree add` does not carry them. Copy them
from the main checkout:

```bash
WT=<your worktree path>
mkdir -p "$WT/vendor/sqlite-vec/darwin-arm64"
cp /Users/julius.van.dis/IdeaProjects/Flock/personal-assistant/vendor/sqlite-vec/darwin-arm64/vec0.dylib "$WT/vendor/sqlite-vec/darwin-arm64/"
cp /Users/julius.van.dis/IdeaProjects/Flock/personal-assistant/.model "$WT/.model"
```

## Start the backend on your own port and store

`server/build.gradle.kts`'s `bootRun` task hardcodes `personal-assistant.db-path` and
`personal-assistant.sqlite-vec-path` as Gradle-configured system properties, which command-line
arguments override (Spring Boot's command-line property source outranks system properties).
`server.port` isn't set there at all — Spring Boot's own default of 8080 is what collides with the
user's backend. Pass `--server.port` and `--personal-assistant.db-path` through `--args` to
`gradlew bootRun`, and run it backgrounded with output to a log file — `bootRun` never returns on
its own:

```bash
DB=<scratch dir>/personal-assistant.sqlite   # e.g. under your scratchpad, never in the repo
"$WT/server/gradlew" -p "$WT/server" bootRun \
  --args="--server.port=8099 --personal-assistant.db-path=$DB" \
  > <scratch dir>/bootrun.log 2>&1 &
disown
```

`sqlite-vec-path` and the model (`personal-assistant.models.running`, from `.model`) stay at the
values `bootRun` derives from the worktree. `bootRun` also points `personal-assistant.models.choice-file`
at the real `.model`, so add `--personal-assistant.models.choice-file=<scratch dir>/.model` if you switch
models, and `omlx.base-url` already points at `127.0.0.1:8000`, so nothing else needs
overriding. Confirm it's up before sending anything — Flyway migrates the schema on startup, so a
successful response means the schema exists too:

```bash
until curl -sf -m 2 http://127.0.0.1:8099/sessions >/dev/null 2>&1; do sleep 5; done
```

It typically takes well under a minute (mostly Gradle/Kotlin compilation) once the model server is
already warm.

## Drive it with curl

`SessionApiTest` (`server/src/test/kotlin/.../adapter/SessionApiTest.kt`) shows every request shape
against a stubbed model; the same shapes work against the real server on your port.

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
(list), `POST /sessions/{id}/close`, `GET /notebook`, `GET /audit`.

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

Stop your backend (find it by the port, not by name — several `java` processes can be running):

```bash
kill "$(lsof -nP -iTCP:8099 -sTCP:LISTEN -t)"
```

Gradle reports `BUILD FAILED` for `bootRun` after a `kill` — that's expected; it means the process
actually stopped rather than shutting down cleanly. Leave the user's app (5173/8080) and the model
server (8000) untouched, and delete nothing from the repo.
