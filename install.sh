#!/bin/sh
# Builds and starts the personal assistant from this checkout:
#   git clone git@github.com:flock-community/personal-assistant.git && cd personal-assistant && ./install.sh
# Needs Docker with the compose plugin, and a model server on this machine (`make serve`; see the README).
# Run it again after a `git pull` to rebuild and restart; the data lives in a Docker volume and stays.
# When that volume has no database yet, it offers to encrypt your plain one into it: the one `make assistant` keeps in
# ~/.local/share/personal-assistant/, else a personal-assistant.db an older checkout kept in the repository.
set -eu

main() {
  command -v docker >/dev/null 2>&1 || die "Docker is not installed. Get it from https://docs.docker.com/get-docker/"
  docker compose version >/dev/null 2>&1 || die "Docker is installed, but not the 'docker compose' plugin."
  docker info >/dev/null 2>&1 || die "Docker is installed, but not running."

  cd "$(dirname "$0")"
  complete_env

  docker compose build
  import_plain_database
  docker compose up -d

  port=$(sed -n 's/^ASSISTANT_PORT=//p' .env)
  echo
  echo "Open http://127.0.0.1:${port:-8080} and enter your passphrase, or choose one on the first run."
  echo "Everything is encrypted with it, and nothing can recover it."
  echo "Stop with 'docker compose stop'; the next start asks for the passphrase again."
}

# The user's real data, unencrypted: from `make assistant`, or from `make backend` before it moved to dev.db.
import_plain_database() {
  plain=""
  for candidate in "${XDG_DATA_HOME:-$HOME/.local/share}/personal-assistant/personal-assistant.db" "$PWD/personal-assistant.db"; do
    if [ -f "$candidate" ]; then plain=$candidate; break; fi
  done
  [ -n "$plain" ] || return 0
  if docker compose run --rm --no-deps --entrypoint test assistant -e /data/personal-assistant.db; then
    echo "The assistant already has a database; $plain stays as it is. Delete it once you no longer need it."
    return 0
  fi
  if [ ! -t 0 ]; then
    echo "Found $plain, unencrypted. Run ./install.sh from a terminal to encrypt it into the assistant."
    return 0
  fi
  answer=$(ask "Found $plain, unencrypted. Encrypt it into the assistant? [Y/n] ")
  case "$answer" in [nN]*) return 0 ;; esac
  docker compose run --rm --no-deps -v "$plain:/import/personal-assistant.db:ro" assistant import /import/personal-assistant.db
  answer=$(ask "Delete the unencrypted $plain now? [y/N] ")
  case "$answer" in
    [yY]*) rm -f "$plain" "$plain-wal" "$plain-shm" "$plain-journal" && echo "Deleted $plain." ;;
    *) echo "Kept $plain. Delete it once the assistant opens with your passphrase." ;;
  esac
}

die() {
  echo "install: $*" >&2
  exit 1
}

# The settings this machine needs. A key already in .env, such as one written for `make backend`, is kept; a missing one
# is added. Edit .env afterwards and run 'docker compose up -d'.
complete_env() {
  touch .env
  [ -z "$(tail -c 1 .env)" ] || echo >>.env
  if [ "$(uname -s)" = Linux ]; then
    add_env PA_ENGINE llama-cpp
    add_env COMPOSE_FILE compose.yaml:compose.linux.yaml
  else
    add_env PA_ENGINE omlx
    model=$(chosen_model)
    if [ -n "$model" ]; then
      add_env PA_MODEL "$model"
    elif ! mentions PA_MODEL; then
      echo "# PA_MODEL=  <- the chat model 'make serve' serves" >>.env
    fi
    add_env PA_EMBEDDING_MODEL Qwen3-Embedding-0.6B-8bit
  fi
  zone=$(timezone)
  [ -z "$zone" ] || add_env PA_PLACE_ZONE "$zone"
  if ! mentions PA_PLACE_LOCATION; then
    location=$(ask "Where are you based, as a city? (the assistant is told this) ")
    if [ -n "$location" ]; then add_env PA_PLACE_LOCATION "$location"; else echo "# PA_PLACE_LOCATION=Amsterdam" >>.env; fi
  fi
}

# Appends KEY=VALUE unless .env sets KEY already.
add_env() {
  grep -q "^$1=" .env || echo "$1=$2" >>.env
}

# Whether .env sets KEY or holds it commented out, so a question answered before is not asked again.
mentions() {
  grep -q "^#* *$1=" .env
}

# The model `make serve` chose, which it writes to .model.
chosen_model() {
  if [ -f .model ]; then tr -d '\n' <.model; fi
}

timezone() {
  if [ -L /etc/localtime ]; then readlink /etc/localtime | sed 's|.*/zoneinfo/||'; fi
}

# Asks on the terminal even when the script itself arrives on a pipe.
ask() {
  if (: </dev/tty) 2>/dev/null; then
    printf '%s' "$1" >/dev/tty
    read -r answer </dev/tty || answer=""
    printf '%s' "$answer"
  fi
}

main "$@"
