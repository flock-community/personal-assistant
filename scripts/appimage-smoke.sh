#!/usr/bin/env bash
# Checks that the AppImage's backend runs on this machine, for the release workflow (PER-212). The backend answers
# without a model server, as the packaged app's does before the first-run screen (ADR 0081), so this starts only the
# sidecar, on scratch folders and a free port. ponytail: the window and the client server are not started; they
# need a display, and the stack a model, before they answer.
set -euo pipefail

appimage=$(realpath "$1")
scratch=$(mktemp -d)
pid=
trap '[ -z "$pid" ] || kill "$pid" 2>/dev/null; rm -rf "$scratch"' EXIT
cd "$scratch"

"$appimage" --appimage-extract >/dev/null
backend=squashfs-root/usr/bin/personal-assistant
if ldd "$backend" | grep libcrypto; then
  echo "$backend links the host's libcrypto: build it with pa-adapters/vendored-openssl (ADR 0030)"
  exit 1
fi

port=$(python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
env -i PATH=/usr/bin:/bin HOME="$scratch" XDG_DATA_HOME="$scratch/data" XDG_CONFIG_HOME="$scratch/config" \
  PA_PORT="$port" PA_DB_PATH="$scratch/smoke.db" PA_DB_ENCRYPTION=key-file PA_DB_KEY_FILE="$scratch/database.key" \
  PA_MODEL_URL=http://127.0.0.1:9 PA_EMBEDDING_URL=http://127.0.0.1:9 PA_WEB_SEARCH_ENABLED=false \
  "$backend" >backend.log 2>&1 &
pid=$!

for _ in $(seq 60); do
  if curl -fs -o /dev/null "http://127.0.0.1:$port/sessions"; then
    [ -s database.key ] || { echo "the backend answers, but made no database key"; exit 1; }
    echo "appimage-smoke: the backend in $(basename "$appimage") answers on /sessions, its database encrypted"
    exit 0
  fi
  kill -0 "$pid" 2>/dev/null || break
  sleep 1
done
cat backend.log
echo "appimage-smoke: the backend did not answer"
exit 1
