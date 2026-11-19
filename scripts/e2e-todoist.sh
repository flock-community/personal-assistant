#!/usr/bin/env bash
# End-to-end check of the Todoist Extension against the real Todoist API (PER-156). Run by hand, never in CI.
#
#   scripts/e2e-todoist.sh /path/to/token-file
#
# The file holds the API token of a scratch Todoist account. The script creates one project at Todoist, starts the dev
# backend on a scratch database and a free port, connects through the HTTP API, keeps only that project, changes it at
# Todoist and asserts that each change arrives locally after one Sync. It removes the project at Todoist and stops the
# backend on every exit path.
#
# The token is read from the file where it is needed: into the environment of the backend, and into the configuration
# that curl reads from a pipe. It is not an argument of any command, not in a file and not printed.
# The backend needs no model server to start: with no model address configured it listens and only the work that
# needs a model fails later. The script runs it with an environment cleared but PATH, a scratch HOME, an empty
# configuration file and PA_DB_ENCRYPTION=off, so it reads none of the user's files and never asks the Keychain.
# It never uses port 18080 (the user's assistant) or 8090 (the dev backend). Needs curl, jq, python3, uuidgen and cargo.
set -euo pipefail

[ "$#" -eq 1 ] && [ -r "$1" ] || { echo "usage: $0 /path/to/todoist-token-file" >&2; exit 2; }
TOKEN_FILE=$1
for tool in curl jq python3 uuidgen cargo; do
  command -v "$tool" >/dev/null || { echo "$tool is needed" >&2; exit 2; }
done

SCRATCH=$(mktemp -d)
NAME="pa-e2e-$(date +%s)"
PORT=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
case $PORT in 18080 | 8090) echo "refusing port $PORT" >&2; exit 2 ;; esac
TODOIST=https://api.todoist.com/api/v1/sync
BACKEND_PID=""
PROJECT=""

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# POST /api/v1/sync with the form fields given as curl arguments. The token goes to curl on a pipe, as a configuration
# line, so no command line holds it.
todoist() {
  printf 'header = "Authorization: Bearer %s"\n' "$(cat "$TOKEN_FILE")" |
    curl -sS --fail -K - "$TODOIST" "$@"
}

command_json() { # type, args as JSON, optional temp id
  jq -nc --arg type "$1" --arg uuid "$(uuidgen)" --arg temp "${3:-}" --argjson args "$2" \
    '{type: $type, uuid: $uuid, args: $args} + (if $temp == "" then {} else {temp_id: $temp} end)'
}

# Sends the commands given as arguments; fails unless each is "ok"; prints the answer.
todoist_commands() {
  local commands response
  commands=$(printf '%s\n' "$@" | jq -sc .)
  response=$(todoist --data-urlencode "commands=$commands")
  jq -e '[.sync_status[] | . == "ok"] | all' <<<"$response" >/dev/null ||
    fail "Todoist refused a command: $(jq -c .sync_status <<<"$response")"
  printf '%s' "$response"
}

cleanup() {
  local status=$?
  set +e
  trap - EXIT INT TERM
  if [ -n "$BACKEND_PID" ]; then
    kill "$BACKEND_PID" 2>/dev/null
    wait "$BACKEND_PID" 2>/dev/null
  fi
  if [ -n "$PROJECT" ]; then
    # Subshells, so a refusal (un-archiving a project that is not archived) does not stop the clean-up.
    (todoist_commands "$(command_json project_unarchive "$(jq -nc --arg id "$PROJECT" '{id: $id}')")") >/dev/null 2>&1
    (todoist_commands "$(command_json project_delete "$(jq -nc --arg id "$PROJECT" '{id: $id}')")") >/dev/null 2>&1
    local left
    left=$(todoist --data-urlencode "sync_token=*" --data-urlencode 'resource_types=["projects"]' 2>/dev/null |
      jq -r --arg id "$PROJECT" '[.projects[]? | select(.id == $id and (.is_deleted | not))] | length')
    if [ "$left" = 0 ]; then echo "the project $NAME is removed at Todoist"; else echo "THE PROJECT $NAME ($PROJECT) MAY BE LEFT AT TODOIST" >&2; fi
  fi
  if [ "$status" -ne 0 ] && [ -f "$SCRATCH/backend.log" ]; then
    echo "--- the end of the backend log" >&2
    tail -n 20 "$SCRATCH/backend.log" >&2
  fi
  rm -r "$SCRATCH"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

api() { # method, path, optional JSON body
  if [ "$#" -ge 3 ]; then
    curl -sS --fail -X "$1" -H 'content-type: application/json' --data "$3" "http://127.0.0.1:$PORT$2"
  else
    curl -sS --fail -X "$1" -H 'content-type: application/json' "http://127.0.0.1:$PORT$2"
  fi
}

expect() { # what, the JSON, a jq filter that must be true
  jq -e "$3" <<<"$2" >/dev/null || fail "$1: $2"
}

synced_at() { api GET /sync | jq -r .syncedAt; }

# Waits for the Sync that was requested after `$1` (the syncedAt of before) to finish.
wait_sync() {
  local deadline=$((SECONDS + 120)) view
  while ((SECONDS < deadline)); do
    view=$(api GET /sync)
    if [ "$(jq -r .running <<<"$view")" = false ]; then
      [ "$(jq -r .problem <<<"$view")" = null ] || fail "the Sync failed: $(jq -r .problem <<<"$view")"
      [ "$(jq -r .syncedAt <<<"$view")" != "$1" ] && return 0
    fi
    sleep 1
  done
  fail "no Sync finished within 120 seconds"
}

sync_now() {
  local before
  before=$(synced_at)
  api POST /sync/run >/dev/null
  wait_sync "$before"
}

echo "1. at Todoist: project $NAME with tasks"
answer=$(todoist_commands "$(command_json project_add "$(jq -nc --arg name "$NAME" '{name: $name}')" "$(uuidgen)")")
PROJECT=$(jq -r '.temp_id_mapping | to_entries[0].value' <<<"$answer")
[ -n "$PROJECT" ] && [ "$PROJECT" != null ] || fail "Todoist gave no id for the project"
A=$(uuidgen)
S=$(uuidgen)
item() { # content, temp id, optional parent temp id, optional due string
  command_json item_add "$(jq -nc --arg content "$1" --arg project "$PROJECT" --arg parent "${3:-}" --arg due "${4:-}" \
    '{content: $content, project_id: $project}
     + (if $parent == "" then {} else {parent_id: $parent} end)
     + (if $due == "" then {} else {due: {string: $due}} end)')" "$2"
}
todoist_commands "$(item keep "$A")" "$(item "complete me" "$(uuidgen)")" "$(item "delete me" "$(uuidgen)")" \
  "$(item "a sub-task" "$S" "$A")" >/dev/null
# Ids at Todoist of the tasks to change after the first Sync, read back from the project's tasks.
ids=$(todoist --data-urlencode "sync_token=*" --data-urlencode 'resource_types=["items"]' |
  jq -c --arg p "$PROJECT" '[.items[] | select(.project_id == $p and (.is_deleted | not))] | map({(.content): .id}) | add')
B=$(jq -r '.["complete me"]' <<<"$ids")
C=$(jq -r '.["delete me"]' <<<"$ids")

echo "2. the backend on port $PORT, scratch database $SCRATCH/e2e.db"
: >"$SCRATCH/config.toml"
cargo build --quiet --bin personal-assistant --manifest-path "$(dirname "$0")/../Cargo.toml"
BIN=$(cargo metadata --format-version 1 --no-deps --manifest-path "$(dirname "$0")/../Cargo.toml" |
  jq -r .target_directory)/debug/personal-assistant
# A subshell, not `env -i VAR=value`: the token is exported with the shell builtin, so no process has it as an argument.
(
  _e2e_path=$PATH _e2e_scratch=$SCRATCH _e2e_port=$PORT _e2e_bin=$BIN _e2e_token=$(cat "$TOKEN_FILE")
  for _e2e_name in $(compgen -e); do
    case $_e2e_name in _e2e_*) ;; *) unset "$_e2e_name" 2>/dev/null || true ;; esac
  done
  export PATH=$_e2e_path HOME=$_e2e_scratch PA_CONFIG="$_e2e_scratch/config.toml" PA_DB_PATH="$_e2e_scratch/e2e.db" \
    PA_DB_ENCRYPTION=off PA_PORT=$_e2e_port NOTEBOOK_PATH="$_e2e_scratch/notebook" TODOIST_API_TOKEN=$_e2e_token
  exec "$_e2e_bin" >"$_e2e_scratch/backend.log" 2>&1
) &
BACKEND_PID=$!
deadline=$((SECONDS + 120))
until curl -sS --fail -o /dev/null "http://127.0.0.1:$PORT/sync" 2>/dev/null; do
  kill -0 "$BACKEND_PID" 2>/dev/null || fail "the backend stopped"
  ((SECONDS < deadline)) || fail "the backend did not answer within 120 seconds"
  sleep 1
done

echo "3. a token and no answer from the user: nothing comes in"
expect "the view" "$(api GET /sync)" '.tokenSet == true and .connected == false'
expect "the tasks" "$(api GET /tasks)" '. == []'

echo "4. connect: none is kept at the start"
before=$(synced_at)
api POST /sync/connect >/dev/null
wait_sync "$before"
expect "the tasks after connect" "$(api GET /tasks)" '. == []'
expect "the projects at Todoist are listed" "$(api GET /sync)" ".projects | map(.projectId) | index(\"$PROJECT\") != null"

echo "5. keep the project: its tasks and sub-task arrive, nothing else"
before=$(synced_at)
api PUT /sync/settings "$(jq -nc --arg p "$PROJECT" '{keepAll: false, projectIds: [$p], intervalMinutes: 5}')" >/dev/null
wait_sync "$before"
expect "the projects" "$(api GET /projects)" ". | length == 1 and .[0].linked == \"todoist\" and .[0].title == \"$NAME\""
tasks=$(api GET /tasks)
expect "the tasks" "$tasks" 'map(.title) | sort == ["complete me", "delete me", "keep"]'
expect "the tasks are linked" "$tasks" 'all(.linked == "todoist")'
keep_id=$(jq -r '.[] | select(.title == "keep") | .taskId' <<<"$tasks")
expect "the sub-task" "$(api GET /subtasks)" ". | length == 1 and .[0].title == \"a sub-task\" and .[0].taskId == \"$keep_id\""

echo "6. at Todoist: create, complete, delete and a repeating task"
todoist_commands "$(item new "$(uuidgen)")" "$(item "repeat me" "$(uuidgen)" "" "every day")" \
  "$(command_json item_close "$(jq -nc --arg id "$B" '{id: $id}')")" \
  "$(command_json item_delete "$(jq -nc --arg id "$C" '{id: $id}')")" >/dev/null
sync_now
tasks=$(api GET /tasks)
expect "the created task is listed" "$tasks" 'map(.title) | index("new") != null'
expect "the completed task is done" "$tasks" 'any(.title == "complete me" and .done == true)'
expect "the deleted task is gone" "$tasks" 'all(.title != "delete me")'
expect "the other task is unchanged" "$tasks" 'any(.title == "keep" and .done == false)'
expect "the repeating task carries its rule" "$tasks" 'any(.title == "repeat me" and (.repeats | tostring | test("every day"; "i")))'

echo "7. at Todoist: archive the project"
todoist_commands "$(command_json project_archive "$(jq -nc --arg id "$PROJECT" '{id: $id}')")" >/dev/null
sync_now
expect "the Project is archived" "$(api GET /projects)" "any(.title == \"$NAME\" and .archived == true)"
# shellcheck disable=SC2016 # the jq filter holds $t, not a shell variable
expect "its tasks are kept" "$(api GET /archived-tasks)" 'map(.title) as $t | (["keep", "complete me", "new"] - $t) == []'

echo ok
