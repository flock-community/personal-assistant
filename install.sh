#!/bin/sh
# Builds and starts the personal assistant from this checkout:
#   git clone git@github.com:flock-community/personal-assistant.git && cd personal-assistant && ./install.sh
# Needs Docker with the compose plugin, and a model server on this machine (`make serve`; see the README).
# Run it again after a `git pull` to rebuild and restart; the data lives in a Docker volume and stays.
# A personal-assistant.db in the checkout, from running the backend with `make backend`, is encrypted into that volume
# when the volume has no database yet. `make backend` uses dev.db from then on.
set -eu

main() {
  command -v docker >/dev/null 2>&1 || die "Docker is not installed. Get it from https://docs.docker.com/get-docker/"
  docker compose version >/dev/null 2>&1 || die "Docker is installed, but not the 'docker compose' plugin."
  docker info >/dev/null 2>&1 || die "Docker is installed, but not running."

  cd "$(dirname "$0")"
  [ -f .env ] || write_env

  docker compose build
  import_plain_database
  docker compose up -d

  port=$(sed -n 's/^ASSISTANT_PORT=//p' .env)
  echo
  echo "Open http://127.0.0.1:${port:-8080} and enter your passphrase, or choose one on the first run."
  echo "Everything is encrypted with it, and nothing can recover it."
  echo "Stop with 'docker compose stop'; the next start asks for the passphrase again."
}

# The unencrypted database `make backend` wrote before it moved to dev.db: the user's real data, in the checkout.
import_plain_database() {
  plain=personal-assistant.db
  [ -f "$plain" ] || return 0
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
  docker compose run --rm --no-deps -v "$PWD/$plain:/import/$plain:ro" assistant import "/import/$plain"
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

# The settings this machine needs, written once. Edit .env afterwards and run 'docker compose up -d'.
write_env() {
  {
    if [ "$(uname -s)" = Linux ]; then
      echo "PA_ENGINE=llama-cpp"
      echo "COMPOSE_FILE=compose.yaml:compose.linux.yaml"
    else
      echo "PA_ENGINE=omlx"
      model=$(chosen_model)
      if [ -n "$model" ]; then echo "PA_MODEL=$model"; else echo "# PA_MODEL=  <- the chat model 'make serve' serves"; fi
      echo "PA_EMBEDDING_MODEL=Qwen3-Embedding-0.6B-8bit"
    fi
    zone=$(timezone)
    [ -n "$zone" ] && echo "PA_PLACE_ZONE=$zone"
    location=$(ask "Where are you based, as a city? (the assistant is told this) ")
    if [ -n "$location" ]; then echo "PA_PLACE_LOCATION=$location"; else echo "# PA_PLACE_LOCATION=Amsterdam"; fi
  } >.env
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
  if [ -r /dev/tty ]; then
    printf '%s' "$1" >/dev/tty
    read -r answer </dev/tty || answer=""
    printf '%s' "$answer"
  fi
}

main "$@"
