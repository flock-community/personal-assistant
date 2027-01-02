#!/usr/bin/env bash
# The real backend and client of this checkout on ports and data of their own: app.sh start | restart | stop.
# The mail, calendar, tasks and notes are copies of demo/, so a change to them never reaches the user's accounts.
# start begins with fresh data, restart keeps it. Runs on macOS's bash 3.2.
#   MODEL_URL=http://127.0.0.1:8000  use the real model instead of the scripted one (the user's Mac: ask first)
#     on Linux also EMBEDDING_URL=http://127.0.0.1:8001; the API key comes from OMLX_API_KEY or LLAMA_API_KEY
#   VERIFY_DIR, VERIFY_PORT, VERIFY_CLIENT_PORT, STUB_PORT  for a second copy next to the first
set -euo pipefail

root=$(cd "$(dirname "$0")/../../.." && pwd)
dir=${VERIFY_DIR:-$root/target/verify}
port=${VERIFY_PORT:-8099} client_port=${VERIFY_CLIENT_PORT:-5399} stub_port=${STUB_PORT:-18000}
model_url=${MODEL_URL:-http://127.0.0.1:$stub_port}

die() { printf '%s\n' "$@" >&2; exit 1; }
listens() { (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }

# Only processes this script started: the pid must still run from this checkout's files.
stop() {
  local pid
  [[ -f "$dir/pids" ]] || return 0
  while read -r pid; do
    [[ "$(ps -ww -p "$pid" -o args= 2>/dev/null)" != *"$root"* ]] || kill "$pid" 2>/dev/null || true
  done < "$dir/pids"
  rm -f "$dir/pids"
  for _ in 1 2 3 4 5 6 7 8 9 10; do listens "$port" || listens "$client_port" || break; sleep 0.5; done
}

start() {
  local p name engine embedding=Qwen3-Embedding-0.6B-8bit
  for p in "$port" "$client_port"; do ! listens "$p" || die "port $p is in use, so nothing was started"; done
  [[ -n "${MODEL_URL:-}" ]] || ! listens "$stub_port" || die "port $stub_port is in use, so nothing was started"
  cd "$root"
  cargo build --bin personal-assistant
  [[ -d client/node_modules ]] || (cd client && npm ci)
  mkdir -p "$dir"
  # The built client, as the user gets it. A dev server would make vite refuse `npm run dev` and the browser tests here.
  (cd client && npm run --silent generate && npx vite build --outDir "$dir/dist" --emptyOutDir --logLevel warn)
  sed "s|^folder = .*|folder = \"$dir/data\"|" demo/demo.toml > "$dir/config.toml"
  grep -qF "folder = \"$dir/data\"" "$dir/config.toml" || die "demo/demo.toml has no folder line any more; fix app.sh"

  if [[ -z "${MODEL_URL:-}" ]]; then
    STUB_PORT=$stub_port nohup node "$root/client/e2e-real/stub-model.mjs" > "$dir/model.log" 2>&1 &
    echo $! >> "$dir/pids"
    name=stand-in engine=llama-cpp
  else
    name=${PA_MODEL:-$(cat .model 2>/dev/null)} || die "no .model here: copy it from the main checkout"
    engine=$([[ "$(uname -s)" == Darwin ]] && echo omlx || echo llama-cpp)
    [[ "$engine" == omlx ]] || embedding=Qwen3-Embedding-0.6B-Q8_0
  fi
  # No .env and no config.toml: neither the user's settings nor their accounts take part in the run.
  PA_CONFIG="$dir/config.toml" PA_DEMO=true PA_PORT=$port PA_ENGINE=$engine PA_MODEL_URL=$model_url PA_MODEL=$name \
    PA_EMBEDDING_URL=${EMBEDDING_URL:-$model_url} PA_EMBEDDING_MODEL=${EMBEDDING_MODEL:-$embedding} nohup "$root/target/debug/personal-assistant" \
    > "$dir/backend.log" 2>&1 &
  echo $! >> "$dir/pids"
  cd client
  BACKEND_URL=http://127.0.0.1:$port nohup node "$root/client/node_modules/vite/bin/vite.js" preview \
    --mode verify --outDir "$dir/dist" --port "$client_port" --strictPort > "$dir/client.log" 2>&1 &
  echo $! >> "$dir/pids"

  for _ in $(seq 60); do
    if curl -sf -m 2 "http://127.0.0.1:$port/sessions" >/dev/null \
      && curl -sf -m 2 "http://127.0.0.1:$client_port/" >/dev/null; then
      echo "client  http://127.0.0.1:$client_port"
      echo "backend http://127.0.0.1:$port"
      echo "model   $([[ -n "${MODEL_URL:-}" ]] && echo "REAL: $name" || echo "SCRIPTED: it echoes, and says nothing about a real model")"
      echo "data    $dir/data  (logs in $dir)"
      return
    fi
    sleep 0.5
  done
  tail -n 15 "$dir"/*.log >&2
  stop
  die "it did not start"
}

case "${1:-}" in
  start) stop; rm -rf "$dir/data"; start ;;
  restart) stop; start ;;
  stop) stop ;;
  *) die "usage: app.sh start | restart | stop" ;;
esac
