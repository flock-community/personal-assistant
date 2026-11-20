#!/usr/bin/env bash
# End-to-end check of the Todoist Extension against the real Todoist API (PER-156, PER-157, PER-158). Run by hand, never in
# CI.
#
#   scripts/e2e-todoist.sh /path/to/token-file
#
# The file holds the API token of a scratch Todoist account. The script creates one project at Todoist, starts the dev
# backend on a scratch database and a free port, connects through the HTTP API, keeps only that project, changes it at
# Todoist and asserts that each change arrives locally after one Sync. Through the backend's HTTP API (PER-157) it then
# ticks a Linked Task with a sub-task, unticks it, and ticks a repeating Linked Task, and asserts at Todoist, by the read
# of one task, that each change was sent. It checks at Todoist that a command sent twice with one uuid is carried out
# once, and that a task ticked here and followed by a disconnect before the Sync stays open at Todoist. Then (PER-158) it
# changes a title here and sees it at Todoist; changes a due day at Todoist and a description here in one interval and
# sees both survive on both sides; changes one title on both sides and sees Todoist's value win here with the mark, and
# dismisses the mark; changes the due day here of tasks that have a time at Todoist and sees the time kept; removes a due
# day here; saves a title with the old description as value and base after Todoist changed the description, and sees
# Todoist keep its description; and tries the due day of a repeating task and gets the refusal. After each edit the whole
# task is read back from Todoist and every field but the ones changed must be as before. Then (PER-158, c and d) it
# creates a Task and a Subtask here and sees each once at Todoist, under the right parent, also when the same item_add
# is sent twice; creates a Task and edits it before the Sync and sees one task with the edited title; deletes a Linked Task
# with its sub-task here and sees both gone at Todoist (404) and here; deletes here a task that was changed at Todoist
# since the last Sync and sees it kept at Todoist and back here with a note; and edits here a task that was deleted at
# Todoist and sees it created again there. Then it deletes here a task that got a sub-task at Todoist since the last Sync
# and sees both kept at Todoist; deletes here a sub-task that has a child at Todoist, checks through the API that the
# child is listed as going with it, and sees both gone at both sides; adds a Subtask here to a task that is then deleted at
# Todoist and sees both created again there; and completes a task here and deletes it before a Sync, and sees it gone at
# Todoist. The open tasks of the project at Todoist are counted before and after each of these steps, so an unexpected
# delete or duplicate fails the run. It removes the project at Todoist and stops the
# backend on every exit path.
#
# The token is read from the file where it is needed: into the body of the request that gives it to the backend (ADR 0051),
# which jq builds from the file and curl reads from a pipe, and into the configuration that curl reads from a pipe for
# Todoist. It is not an argument of any command, not in another file and not printed.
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
TODOIST_API=https://api.todoist.com/api/v1
TODOIST=$TODOIST_API/sync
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

# The task as Todoist has it, by id: the read the Extension makes after a command.
todoist_task() {
  printf 'header = "Authorization: Bearer %s"\n' "$(cat "$TOKEN_FILE")" |
    curl -sS --fail -K - "$TODOIST_API/tasks/$1"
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

# The fields of a task at Todoist that an edit here could change by mistake, as one JSON object.
snapshot() { # id at Todoist
  todoist_task "$1" | jq -cS \
    '{content, description, date: (.due.date // null), timezone: (.due.timezone // null),
      recurring: (.due.is_recurring // false), checked, parent: .parent_id}'
}

# Reads the whole task back from Todoist and fails unless it is the snapshot `$3` with the keys of the JSON object `$4`
# replaced and no other field different. The keys in the optional JSON array `$5` are not compared.
task_is() { # what, id at Todoist, snapshot before, the changed keys as JSON, optional keys to leave out
  local now
  now=$(snapshot "$2")
  jq -e --argjson before "$3" --argjson changes "$4" --argjson skip "${5:-[]}" \
    'def bare: delpaths([$skip[] | [.]]); (. | bare) == (($before + $changes) | bare)' <<<"$now" >/dev/null ||
    fail "$1: Todoist has $now, expected $3 with $4 changed"
}

expect() { # what, the JSON, a jq filter that must be true
  jq -e "$3" <<<"$2" >/dev/null || fail "$1: $2"
}

# The view of the Todoist Extension in the list GET /sync answers.
sync_view() { api GET /sync | jq -c '.[] | select(.id == "todoist")'; }

synced_at() { sync_view | jq -r .syncedAt; }

# Waits for the Sync that was requested after `$1` (the syncedAt of before) to finish.
wait_sync() {
  local deadline=$((SECONDS + 120)) view
  while ((SECONDS < deadline)); do
    view=$(sync_view)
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
  api POST /sync/todoist/run >/dev/null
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
# A subshell, not `env -i`: it clears the environment with shell builtins, so the backend gets PATH, HOME and the PA_ variables only.
(
  _e2e_path=$PATH _e2e_scratch=$SCRATCH _e2e_port=$PORT _e2e_bin=$BIN
  for _e2e_name in $(compgen -e); do
    case $_e2e_name in _e2e_*) ;; *) unset "$_e2e_name" 2>/dev/null || true ;; esac
  done
  export PATH=$_e2e_path HOME=$_e2e_scratch PA_CONFIG="$_e2e_scratch/config.toml" PA_DB_PATH="$_e2e_scratch/e2e.db" \
    PA_DB_ENCRYPTION=off PA_PORT=$_e2e_port NOTEBOOK_PATH="$_e2e_scratch/notebook"
  exec "$_e2e_bin" >"$_e2e_scratch/backend.log" 2>&1
) &
BACKEND_PID=$!
deadline=$((SECONDS + 120))
until curl -sS --fail -o /dev/null "http://127.0.0.1:$PORT/sync" 2>/dev/null; do
  kill -0 "$BACKEND_PID" 2>/dev/null || fail "the backend stopped"
  ((SECONDS < deadline)) || fail "the backend did not answer within 120 seconds"
  sleep 1
done

echo "3. the token is stored through the API; with no answer from the user nothing comes in"
jq -Rs '{token: (. | rtrimstr("\n"))}' <"$TOKEN_FILE" |
  curl -sS --fail -X PUT -H 'content-type: application/json' --data-binary @- \
    "http://127.0.0.1:$PORT/sync/todoist/token" >/dev/null
expect "the view" "$(sync_view)" '.tokenSet == true and .connected == false and .changesApproved == false'
expect "the tasks" "$(api GET /tasks)" '. == []'

echo "4. connect: none is kept at the start"
before=$(synced_at)
api POST /sync/todoist/connect >/dev/null
wait_sync "$before"
# The answer to the dialog that says a completed or reopened task is changed at Todoist: its version is stored with it.
expect "the answer covers the changes" "$(sync_view)" '.connected == true and .changesApproved == true'
expect "the tasks after connect" "$(api GET /tasks)" '. == []'
expect "the projects at Todoist are listed" "$(sync_view)" ".projects | map(.projectId) | index(\"$PROJECT\") != null"

echo "5. keep the project: its tasks and sub-task arrive, nothing else"
before=$(synced_at)
api PUT /sync/todoist/settings "$(jq -nc --arg p "$PROJECT" '{keepAll: false, projectIds: [$p], intervalMinutes: 5}')" >/dev/null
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

# The id at Todoist of the open task with this content in the project.
id_of() {
  todoist --data-urlencode "sync_token=*" --data-urlencode 'resource_types=["items"]' |
    jq -r --arg p "$PROJECT" --arg c "$1" '.items[] | select(.project_id == $p and .content == $c and (.is_deleted | not)) | .id'
}
local_id() { api GET /tasks | jq -r --arg t "$1" '.[] | select(.title == $t) | .taskId'; }

echo "7. in the app: tick a Linked Task; the next Sync sends it, and Todoist has it and its sub-task completed"
KEEP=$(id_of keep)
SUB=$(id_of "a sub-task")
ticked=$(api PUT "/tasks/$(local_id keep)/done" '{"done": true}')
expect "the tick is kept and waits" "$ticked" '.done == true and .pending == true'
expect "the sub-task waits too" "$(api GET /subtasks)" 'all(.pending == true and .done == true)'
sync_now
expect "nothing waits after the Sync" "$(api GET /tasks)" 'all(.pending == false)'
expect "keep is completed at Todoist" "$(todoist_task "$KEEP")" '.checked == true'
expect "its sub-task is completed at Todoist" "$(todoist_task "$SUB")" '.checked == true'
# shellcheck disable=SC2016 # the jq filter holds $sent, not a shell variable
expect "each send has a Disclosure that belongs to no Session" "$(api GET /disclosures)" \
  '(map(select(.tool == "complete")) as $sent
    | ($sent | length) >= 2 and ($sent | all(.sessionId == null and .replyId == null and .connector == "todoist")))'

echo "8. in the app: untick it; Todoist has it open again"
reopened=$(api PUT "/tasks/$(local_id keep)/done" '{"done": false}')
expect "the untick waits" "$reopened" '.done == false and .pending == true'
sync_now
expect "keep is open locally" "$(api GET /tasks)" 'any(.title == "keep" and .done == false and .pending == false)'
expect "keep is open at Todoist" "$(todoist_task "$KEEP")" '.checked == false'

echo "9. in the app: tick a repeating task; it stays not done with a later due day"
REPEAT=$(id_of "repeat me")
due_before=$(api GET /tasks | jq -r '.[] | select(.title == "repeat me") | .due')
[ -n "$due_before" ] && [ "$due_before" != null ] || fail "the repeating task has no due day"
ticked=$(api PUT "/tasks/$(local_id "repeat me")/done" '{"done": true}')
expect "the tick waits" "$ticked" '.pending == true'
sync_now
expect "the repeating task is not done, not waiting, and due later" "$(api GET /tasks)" \
  "any(.title == \"repeat me\" and .done == false and .pending == false and .due > \"$due_before\")"
expect "Todoist has it open with the same due day" "$(todoist_task "$REPEAT")" \
  "(.checked == false) and (.due.date[0:10] > \"$due_before\")"

echo "10. at Todoist: a command sent twice with one uuid is carried out once"
todoist_commands "$(item twice "$(uuidgen)" "" "every day")" >/dev/null
TWICE=$(id_of twice)
due_start=$(todoist_task "$TWICE" | jq -r '.due.date[0:10]')
close=$(command_json item_close "$(jq -nc --arg id "$TWICE" '{id: $id}')")
uuid=$(jq -r .uuid <<<"$close")
first=$(todoist_commands "$close")
expect "the first send is ok" "$first" ".sync_status[\"$uuid\"] == \"ok\""
due_once=$(todoist_task "$TWICE" | jq -r '.due.date[0:10]')
second=$(todoist_commands "$close")
expect "the second send is ok" "$second" ".sync_status[\"$uuid\"] == \"ok\""
due_twice=$(todoist_task "$TWICE" | jq -r '.due.date[0:10]')
[ "$due_once" != "$due_start" ] || fail "the first close did not move the due day ($due_start)"
[ "$due_twice" = "$due_once" ] || fail "the same uuid was carried out twice ($due_once, then $due_twice)"

echo "11. in the app: disconnect, then tick a task; nothing is sent, also not after the reconnect"
# A change asks for a Sync at once, so the disconnect comes first: a tick made while not connected must never be sent.
NEW=$(id_of new)
api POST /sync/todoist/disconnect >/dev/null
ticked=$(api PUT "/tasks/$(local_id new)/done" '{"done": true}')
expect "the tick is taken here" "$ticked" '.done == true'
api POST /sync/todoist/run >/dev/null
until [ "$(sync_view | jq -r .running)" = false ]; do sleep 1; done
sleep 3
expect "new is still open at Todoist" "$(todoist_task "$NEW")" '.checked == false'
expect "no Disclosure was written for it" "$(api GET /disclosures)" "all(.arguments | contains(\"$NEW\") | not)"
before=$(synced_at)
api POST /sync/todoist/connect >/dev/null
wait_sync "$before"
expect "new is still open at Todoist after the reconnect" "$(todoist_task "$NEW")" '.checked == false'
expect "after the reconnect the read puts Todoist's state back" "$(api GET /tasks)" \
  'any(.title == "new" and .done == false and .pending == false)'

echo "12. in the app: change a title; the Sync sends it and Todoist has the new title and nothing else changed"
before=$(snapshot "$NEW")
edited=$(api PUT "/tasks/$(local_id new)" '{"title": "new, renamed", "description": ""}')
expect "the edit waits" "$edited" '.title == "new, renamed" and .pending == true'
sync_now
expect "nothing waits after the Sync" "$(api GET /tasks)" 'all(.pending == false)'
task_is "the title edit leaves description and due as they were" "$NEW" "$before" '{"content": "new, renamed"}'
# shellcheck disable=SC2016 # the jq filter holds $sent, not a shell variable
expect "the edit has a Disclosure with no Session that holds the text and no due day" "$(api GET /disclosures)" \
  '(map(select(.tool == "change")) as $sent
    | ($sent | length) >= 1
      and ($sent | all(.sessionId == null and .connector == "todoist"))
      and ($sent | any((.arguments | fromjson) | .title == "new, renamed" and has("due") == false)))'

# A day n days from today, as YYYY-MM-DD.
day_in() { python3 -I -c 'import datetime, sys; print(datetime.date.today() + datetime.timedelta(days=int(sys.argv[1])))' "$1"; }
DAY1=$(day_in 7)
DAY2=$(day_in 14)

echo "13. a due day changed at Todoist and a description changed here in one interval: both survive on both sides"
todoist_commands "$(command_json item_update "$(jq -nc --arg id "$KEEP" --arg d "$DAY1" '{id: $id, due: {date: $d}}')")" >/dev/null
before=$(snapshot "$KEEP")
edited=$(api PUT "/tasks/$(local_id keep)" '{"title": "keep", "description": "written here"}')
expect "the edit waits" "$edited" '.description == "written here"'
sync_now
expect "both changes are here and nothing is marked" "$(api GET /tasks)" \
  "any(.title == \"keep\" and .description == \"written here\" and .due == \"$DAY1\" and .pending == false and .replaced == null)"
task_is "both changes are at Todoist, the title and the day are as they were" "$KEEP" "$before" '{"description": "written here"}'
expect "the day is the one set at Todoist" "$before" ".date[0:10] == \"$DAY1\"" 

echo "14. one title changed on both sides: Todoist's value wins here, with the mark, and is not overwritten at Todoist"
todoist_commands "$(command_json item_update "$(jq -nc --arg id "$KEEP" '{id: $id, content: "keep: theirs"}')")" >/dev/null
before=$(snapshot "$KEEP")
edited=$(api PUT "/tasks/$(local_id keep)" "$(jq -nc --arg d "$DAY1" '{title: "keep: mine", description: "written here", due: $d}')")
expect "the edit waits" "$edited" '.title == "keep: mine"'
sync_now
tasks=$(api GET /tasks)
expect "Todoist's title is kept here and the user's is named" "$tasks" \
  'any(.title == "keep: theirs" and .pending == false and .replaced.title == "keep: mine")'
task_is "nothing at Todoist was overwritten" "$KEEP" "$before" '{}'
expect "Todoist's title is the one it had" "$before" '.content == "keep: theirs" and .description == "written here"'
dismissed=$(api DELETE "/tasks/$(local_id "keep: theirs")/replaced")
expect "dismissing clears the mark" "$dismissed" '.replaced == null and .title == "keep: theirs"'
expect "it stays cleared" "$(api GET /tasks)" 'all(.replaced == null)'

echo "15. a due day changed here for tasks that have a time at Todoist: the time of day stays"
todoist_commands \
  "$(command_json item_add "$(jq -nc --arg p "$PROJECT" '{content: "timed", project_id: $p, due: {string: "tomorrow at 10:00"}}')" "$(uuidgen)")" \
  "$(command_json item_add "$(jq -nc --arg p "$PROJECT" '{content: "zoned", project_id: $p, due: {string: "tomorrow at 10:00", timezone: "Europe/Amsterdam"}}')" "$(uuidgen)")" >/dev/null
sync_now
TIMED=$(id_of timed)
ZONED=$(id_of zoned)
expect "timed has a floating time" "$(todoist_task "$TIMED")" '.due.date | test("T10:00:00")'
expect "zoned has a time in a zone" "$(todoist_task "$ZONED")" '.due.timezone == "Europe/Amsterdam"'
timed_before=$(snapshot "$TIMED")
zoned_before=$(snapshot "$ZONED")
for title in timed zoned; do
  edited=$(api PUT "/tasks/$(local_id "$title")" "$(jq -nc --arg t "$title" --arg d "$DAY2" '{title: $t, description: "", due: $d}')")
  expect "the due day waits" "$edited" ".due == \"$DAY2\" and .pending == true"
done
sync_now
expect "nothing waits" "$(api GET /tasks)" 'all(.pending == false)'
task_is "timed keeps its title and description, its time zone, and is open" "$TIMED" "$timed_before" '{}' '["date"]'
expect "timed has the new day at 10:00" "$(todoist_task "$TIMED")" ".due.date | test(\"^${DAY2}T10:00:00\")"
task_is "zoned keeps its title and description, its zone, and is open" "$ZONED" "$zoned_before" '{}' '["date"]'
zoned=$(todoist_task "$ZONED")
expect "zoned keeps its zone" "$zoned" '.due.timezone == "Europe/Amsterdam"'
local_time=$(python3 -I -c 'import datetime, sys, zoneinfo
due = datetime.datetime.fromisoformat(sys.argv[1].replace("Z", "+00:00"))
print(due.astimezone(zoneinfo.ZoneInfo(sys.argv[2])).strftime("%Y-%m-%dT%H:%M"))' "$(jq -r .due.date <<<"$zoned")" "$(jq -r .due.timezone <<<"$zoned")")
[ "$local_time" = "${DAY2}T10:00" ] || fail "zoned is due $local_time in its zone, not ${DAY2}T10:00"
expect "the local copies have the new day" "$(api GET /tasks)" \
  "(map(select(.title == \"timed\" or .title == \"zoned\")) | length == 2) and all(.title != \"timed\" and .title != \"zoned\" or .due == \"$DAY2\")"

echo "16. in the app: remove a due day; Todoist has none and nothing else changed"
before=$(snapshot "$KEEP")
expect "keep has a due day to remove" "$before" '.date != null'
edited=$(api PUT "/tasks/$(local_id "keep: theirs")" '{"title": "keep: theirs", "description": "written here"}')
expect "the removal waits" "$edited" '.due == null and .pending == true'
sync_now
expect "nothing waits and no mark is shown" "$(api GET /tasks)" 'all(.pending == false and .replaced == null)'
expect "Todoist has no due day" "$(todoist_task "$KEEP")" '.due == null'
task_is "the removal leaves title, description and the rest as they were" "$KEEP" "$before" \
  '{"date": null, "timezone": null, "recurring": false}'

echo "17. a description changed at Todoist while an edit form was open: saving a new title does not write the old one back"
todoist_commands "$(command_json item_update "$(jq -nc --arg id "$KEEP" '{id: $id, description: "from Todoist"}')")" >/dev/null
sync_now
expect "the new description is here" "$(api GET /tasks)" 'any(.title == "keep: theirs" and .description == "from Todoist")'
before=$(snapshot "$KEEP")
# The form was opened before the Sync: it holds the old description as its value and as its base.
base='{"title": "keep: theirs", "description": "written here", "due": null}'
edited=$(api PUT "/tasks/$(local_id "keep: theirs")" \
  "$(jq -nc --argjson base "$base" '{title: "keep: saved", description: "written here", due: null, base: $base}')")
expect "the new description is kept here" "$edited" '.title == "keep: saved" and .description == "from Todoist"'
sync_now
task_is "Todoist has the new title and still its own description" "$KEEP" "$before" '{"content": "keep: saved"}'
expect "the description at Todoist is Todoist's" "$before" '.description == "from Todoist"'

echo "18. the due day of a repeating task cannot be changed here: refused, and Todoist still has its rule"
before=$(snapshot "$REPEAT")
rule=$(todoist_task "$REPEAT" | jq -c '.due | {string, is_recurring}')
code=$(curl -sS -o "$SCRATCH/refused.json" -w '%{http_code}' -X PUT -H 'content-type: application/json' \
  --data "$(jq -nc --arg d "$DAY2" '{title: "repeat me", description: "", due: $d}')" \
  "http://127.0.0.1:$PORT/tasks/$(local_id "repeat me")")
[ "$code" = 409 ] || fail "the due day of a repeating task answered $code, not 409"
expect "the refusal names the repeat" "$(cat "$SCRATCH/refused.json")" '.code == "repeating-task"'
sync_now
expect "nothing waits" "$(api GET /tasks)" 'all(.pending == false)'
task_is "the repeating task is as it was" "$REPEAT" "$before" '{}'
[ "$(todoist_task "$REPEAT" | jq -c '.due | {string, is_recurring}')" = "$rule" ] || fail "the repeat rule at Todoist changed: $rule"
expect "the rule is still at Todoist" "$(todoist_task "$REPEAT")" '.due.is_recurring == true and (.due.string | test("every day"; "i"))'

# How many open tasks the project has at Todoist, and how many of them have this content.
open_count() {
  todoist --data-urlencode "sync_token=*" --data-urlencode 'resource_types=["items"]' |
    jq -r --arg p "$PROJECT" '[.items[] | select(.project_id == $p and (.is_deleted | not) and (.checked | not))] | length'
}
titled_count() { # content
  todoist --data-urlencode "sync_token=*" --data-urlencode 'resource_types=["items"]' |
    jq -r --arg p "$PROJECT" --arg c "$1" '[.items[] | select(.project_id == $p and .content == $c and (.is_deleted | not))] | length'
}
expect_count() { # what, the number of open tasks expected at Todoist
  local now
  now=$(open_count)
  [ "$now" = "$2" ] || fail "$1: the project has $now open tasks at Todoist, expected $2 (an unexpected delete or duplicate)"
}
# The HTTP status of the read of one task by id: 404 for a task that is deleted.
todoist_status() {
  printf 'header = "Authorization: Bearer %s"\n' "$(cat "$TOKEN_FILE")" |
    curl -sS -o /dev/null -w '%{http_code}' -K - "$TODOIST_API/tasks/$1"
}
local_project() { api GET /projects | jq -r '.[] | select(.linked == "todoist") | .projectId'; }

COUNT=$(open_count)
echo "19. in the app: add a Task to the kept project; the Sync adds it at Todoist once, and it is linked here"
created=$(api POST /tasks "$(jq -nc --arg p "$(local_project)" '{title: "made here", description: "", projectId: $p}')")
expect "the new task waits and has no link yet" "$created" '.pending == true and .linked == null'
sync_now
COUNT=$((COUNT + 1))
[ "$(titled_count "made here")" = 1 ] || fail "'made here' is not at Todoist exactly once"
expect_count "after the create" "$COUNT"
expect "the task is linked and nothing waits" "$(api GET /tasks)" '[.[] | select(.title == "made here")] | length == 1 and all(.linked == "todoist" and .pending == false)'
MADE=$(id_of "made here")
expect "it is in the kept project at Todoist and not a sub-task" "$(todoist_task "$MADE")" ".project_id == \"$PROJECT\" and .parent_id == null"
# shellcheck disable=SC2016 # the jq filter holds $sent, not a shell variable
expect "the create has a Disclosure with no Session that holds what was sent" "$(api GET /disclosures)" \
  '(map(select(.tool == "create")) as $sent
    | ($sent | length) >= 1
      and ($sent | all(.sessionId == null and .connector == "todoist"))
      and ($sent | any((.arguments | fromjson) | .title == "made here" and has("child_order") == false and has("priority") == false)))'

echo "20. in the app: add a Subtask to it; Todoist has it under that task"
created=$(api POST "/tasks/$(local_id "made here")/subtasks" '{"title": "made sub", "description": ""}')
expect "the new sub-task waits and has no link yet" "$created" '.pending == true and .linked == null'
sync_now
COUNT=$((COUNT + 1))
[ "$(titled_count "made sub")" = 1 ] || fail "'made sub' is not at Todoist exactly once"
MADE_SUB=$(id_of "made sub")
expect "the sub-task is under the right parent" "$(todoist_task "$MADE_SUB")" ".parent_id == \"$MADE\" and .project_id == \"$PROJECT\""
expect_count "after the sub-task" "$COUNT"
expect "the sub-task is linked" "$(api GET /subtasks)" 'any(.title == "made sub" and .linked == "todoist" and .pending == false)'

echo "21. in the app: add a Task and rename it at once; Todoist has one task, with the new title"
created=$(api POST /tasks "$(jq -nc --arg p "$(local_project)" '{title: "first title", description: "", projectId: $p}')")
api PUT "/tasks/$(jq -r .taskId <<<"$created")" '{"title": "edited title", "description": ""}' >/dev/null
sync_now
COUNT=$((COUNT + 1))
[ "$(titled_count "edited title")" = 1 ] || fail "'edited title' is not at Todoist exactly once"
[ "$(titled_count "first title")" = 0 ] || fail "'first title' is at Todoist"
expect_count "after the create and the rename" "$COUNT"
expect "one linked task here with the edited title and nothing waits" "$(api GET /tasks)" \
  '[.[] | select(.title == "edited title")] | length == 1 and all(.title != "first title") and all(.pending == false)'

echo "22. at Todoist: the same item_add sent twice with one uuid makes one task, and the same id"
command=$(command_json item_add "$(jq -nc --arg p "$PROJECT" '{content: "replayed", project_id: $p}')" "$(uuidgen)")
temp=$(jq -r .temp_id <<<"$command")
first=$(todoist_commands "$command")
second=$(todoist_commands "$command")
[ "$(jq -r --arg t "$temp" '.temp_id_mapping[$t]' <<<"$first")" = "$(jq -r --arg t "$temp" '.temp_id_mapping[$t]' <<<"$second")" ] ||
  fail "the second item_add answered another id: $first, $second"
[ "$(titled_count replayed)" = 1 ] || fail "'replayed' is not at Todoist exactly once"
COUNT=$((COUNT + 1))
expect_count "after the replayed create" "$COUNT"
sync_now
expect "the replayed task is here once" "$(api GET /tasks)" '[.[] | select(.title == "replayed")] | length == 1'
expect_count "after the Sync that read it" "$COUNT"

echo "23. in the app: delete a Linked Task with a sub-task; both are gone at Todoist (404) and here"
deleted=$(api DELETE "/tasks/$(local_id "made here")")
expect "the delete is marked and hidden" "$deleted" '.deleting == true'
expect "no list shows the Task or its Subtask" "$(api GET /tasks)" 'all(.title != "made here")'
expect "nor the Subtask" "$(api GET /subtasks)" 'all(.title != "made sub")'
sync_now
COUNT=$((COUNT - 2))
[ "$(todoist_status "$MADE")" = 404 ] || fail "'made here' is still at Todoist"
[ "$(todoist_status "$MADE_SUB")" = 404 ] || fail "'made sub' is still at Todoist"
expect_count "after the delete" "$COUNT"
expect "they are gone here too" "$(api GET /tasks)" 'all(.title != "made here")'
expect "and the sub-task" "$(api GET /subtasks)" 'all(.title != "made sub")'
# shellcheck disable=SC2016 # the jq filter holds $sent, not a shell variable
expect "the delete has a Disclosure with no Session" "$(api GET /disclosures)" \
  '(map(select(.tool == "delete")) as $sent
    | ($sent | length) >= 1 and ($sent | all(.sessionId == null and .connector == "todoist")))'

echo "24. in the app: delete a task that was changed at Todoist since the last Sync; it stays at Todoist and comes back here"
TIMED_LOCAL=$(local_id timed)
todoist_commands "$(command_json item_update "$(jq -nc --arg id "$TIMED" '{id: $id, content: "timed: theirs"}')")" >/dev/null
api DELETE "/tasks/$TIMED_LOCAL" >/dev/null
sync_now
[ "$(todoist_status "$TIMED")" = 200 ] || fail "'timed' was deleted at Todoist although it was changed there"
expect "Todoist still has it, with its own title" "$(todoist_task "$TIMED")" '.content == "timed: theirs" and .checked == false'
expect_count "after the delete that was not sent" "$COUNT"
expect "it is back here with Todoist's title and a note" "$(api GET /tasks)" \
  'any(.title == "timed: theirs" and .linked == "todoist" and .pending == false and .notice == "changed-at-connector")'
dismissed=$(api DELETE "/tasks/$(local_id "timed: theirs")/replaced")
expect "dismissing clears the note" "$dismissed" '.notice == null'

echo "25. in the app: edit a task that was deleted at Todoist; it is created again there, linked here to the new id"
todoist_commands "$(item doomed "$(uuidgen)")" >/dev/null
sync_now
COUNT=$((COUNT + 1))
DOOMED=$(id_of doomed)
DOOMED_LOCAL=$(local_id doomed)
expect_count "after the task was added at Todoist" "$COUNT"
todoist_commands "$(command_json item_delete "$(jq -nc --arg id "$DOOMED" '{id: $id}')")" >/dev/null
api PUT "/tasks/$DOOMED_LOCAL" '{"title": "doomed, edited", "description": ""}' >/dev/null
sync_now
[ "$(titled_count "doomed, edited")" = 1 ] || fail "'doomed, edited' is not at Todoist exactly once"
[ "$(todoist_status "$DOOMED")" = 404 ] || fail "the old task is still at Todoist"
expect_count "after the task was created again" "$COUNT"
expect "the same task here is linked to the new id and nothing waits" "$(api GET /tasks)" \
  "[.[] | select(.title == \"doomed, edited\")] | length == 1 and all(.taskId == \"$DOOMED_LOCAL\" and .linked == \"todoist\" and .pending == false)"
[ "$(id_of "doomed, edited")" != "$DOOMED" ] || fail "the new task has the old id"

sub_local() { api GET /subtasks | jq -r --arg t "$1" '.[] | select(.title == $t) | .subtaskId'; }

echo "26. in the app: delete a task after a sub-task was added to it at Todoist; both stay at Todoist and the task is back here"
todoist_commands "$(item "parent two" "$(uuidgen)")" >/dev/null
sync_now
COUNT=$((COUNT + 1))
PARENT2=$(id_of "parent two")
PARENT2_LOCAL=$(local_id "parent two")
expect_count "after the task was added at Todoist" "$COUNT"
# The sub-task is added at Todoist first: a delete here asks for a Sync at once.
todoist_commands "$(item "late child" "$(uuidgen)" "$PARENT2")" >/dev/null
COUNT=$((COUNT + 1))
deleted=$(api DELETE "/tasks/$PARENT2_LOCAL")
expect "the delete is marked and hidden" "$deleted" '.deleting == true'
sync_now
[ "$(todoist_status "$PARENT2")" = 200 ] || fail "'parent two' was deleted at Todoist although a sub-task was added to it there"
CHILD2=$(id_of "late child")
[ "$(todoist_status "$CHILD2")" = 200 ] || fail "'late child' was deleted at Todoist"
expect_count "after the delete that was not sent" "$COUNT"
expect "the task is back here with a note" "$(api GET /tasks)" \
  'any(.title == "parent two" and .linked == "todoist" and .pending == false and .notice == "changed-at-connector")'
expect "the new sub-task is here" "$(api GET /subtasks)" 'any(.title == "late child" and .linked == "todoist")'
api DELETE "/tasks/$PARENT2_LOCAL/replaced" >/dev/null

echo "27. in the app: delete a sub-task that has a child at Todoist; the question lists the child, and both are gone on both sides"
todoist_commands "$(item "grandchild" "$(uuidgen)" "$CHILD2")" >/dev/null
sync_now
COUNT=$((COUNT + 1))
GRAND=$(id_of grandchild)
expect_count "after the grandchild was added at Todoist" "$COUNT"
# shellcheck disable=SC2016 # the jq filter holds $below, not a shell variable
expect "the sub-task lists the one below it, which goes with it" "$(api GET /subtasks)" \
  '([.[] | select(.title == "grandchild") | .subtaskId]) as $below
   | any(.[]; .title == "late child" and .below == $below and ($below | length) == 1)'
deleted=$(api DELETE "/subtasks/$(sub_local "late child")")
expect "the answer lists what goes with it" "$deleted" '.deleting == true and (.below | length) == 1'
expect "no list shows either" "$(api GET /subtasks)" 'all(.title != "late child" and .title != "grandchild")'
sync_now
COUNT=$((COUNT - 2))
[ "$(todoist_status "$CHILD2")" = 404 ] || fail "'late child' is still at Todoist"
[ "$(todoist_status "$GRAND")" = 404 ] || fail "'grandchild' is still at Todoist"
expect_count "after the delete" "$COUNT"
expect "both are gone here" "$(api GET /subtasks)" 'all(.title != "late child" and .title != "grandchild")'
expect "the parent stays" "$(api GET /tasks)" 'any(.title == "parent two")'

echo "28. in the app: add a Subtask to a task that is deleted at Todoist; the task and the Subtask are created again there"
todoist_commands "$(item "orphan parent" "$(uuidgen)")" >/dev/null
sync_now
COUNT=$((COUNT + 1))
ORPHAN=$(id_of "orphan parent")
ORPHAN_LOCAL=$(local_id "orphan parent")
expect_count "after the task was added at Todoist" "$COUNT"
todoist_commands "$(command_json item_delete "$(jq -nc --arg id "$ORPHAN" '{id: $id}')")" >/dev/null
COUNT=$((COUNT - 1))
expect_count "after the task was deleted at Todoist" "$COUNT"
api POST "/tasks/$ORPHAN_LOCAL/subtasks" '{"title": "orphan child", "description": ""}' >/dev/null
sync_now
COUNT=$((COUNT + 2))
[ "$(todoist_status "$ORPHAN")" = 404 ] || fail "the old task is still at Todoist"
[ "$(titled_count "orphan parent")" = 1 ] || fail "'orphan parent' is not at Todoist exactly once"
[ "$(titled_count "orphan child")" = 1 ] || fail "'orphan child' is not at Todoist exactly once"
expect_count "after both were created again" "$COUNT"
expect "the child is under the new task" "$(todoist_task "$(id_of "orphan child")")" ".parent_id == \"$(id_of "orphan parent")\""
expect "the same task here is linked to the new id and nothing waits" "$(api GET /tasks)" \
  "[.[] | select(.title == \"orphan parent\")] | length == 1 and all(.taskId == \"$ORPHAN_LOCAL\" and .linked == \"todoist\" and .pending == false)"
expect "its Subtask is linked and nothing waits" "$(api GET /subtasks)" \
  'any(.title == "orphan child" and .linked == "todoist" and .pending == false)'

echo "29. in the app: complete a task and delete it before the Sync; it is gone at Todoist"
todoist_commands "$(item "tick then delete" "$(uuidgen)")" >/dev/null
sync_now
COUNT=$((COUNT + 1))
TICKED=$(id_of "tick then delete")
TICKED_LOCAL=$(local_id "tick then delete")
expect_count "after the task was added at Todoist" "$COUNT"
api PUT "/tasks/$TICKED_LOCAL/done" '{"done": true}' >/dev/null
api DELETE "/tasks/$TICKED_LOCAL" >/dev/null
sync_now
COUNT=$((COUNT - 1))
[ "$(todoist_status "$TICKED")" = 404 ] || fail "'tick then delete' is still at Todoist"
expect_count "after the delete" "$COUNT"
expect "it is gone here, with no note about a change at Todoist" "$(api GET /tasks)" 'all(.title != "tick then delete")'

echo "30. at Todoist: archive the project"
todoist_commands "$(command_json project_archive "$(jq -nc --arg id "$PROJECT" '{id: $id}')")" >/dev/null
sync_now
expect "the Project is archived" "$(api GET /projects)" "any(.title == \"$NAME\" and .archived == true)"
# shellcheck disable=SC2016 # the jq filter holds $t, not a shell variable
expect "its tasks are kept" "$(api GET /archived-tasks)" 'map(.title) as $t | (["keep: saved", "complete me", "new, renamed"] - $t) == []'

echo ok
