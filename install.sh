#!/bin/sh
# Installs and starts the personal assistant:
#   curl -fsSL https://raw.githubusercontent.com/flock-community/personal-assistant/main/install.sh | sh
# Needs Docker with the compose plugin, and a model server on this machine (`make serve`; see the README).
set -eu

REPO_RAW="${PERSONAL_ASSISTANT_RAW:-https://raw.githubusercontent.com/flock-community/personal-assistant/main}"
DIR="${PERSONAL_ASSISTANT_HOME:-$HOME/personal-assistant}"

main() {
  command -v docker >/dev/null 2>&1 || die "Docker is not installed. Get it from https://docs.docker.com/get-docker/"
  docker compose version >/dev/null 2>&1 || die "Docker is installed, but not the 'docker compose' plugin."
  docker info >/dev/null 2>&1 || die "Docker is installed, but not running."

  mkdir -p "$DIR"
  cd "$DIR"
  fetch compose.yaml
  [ "$(uname -s)" = Linux ] && fetch compose.linux.yaml
  [ -f .env ] || write_env

  docker compose pull
  docker compose up -d

  port=$(sed -n 's/^ASSISTANT_PORT=//p' .env)
  echo
  echo "Open http://127.0.0.1:${port:-8080} and choose a passphrase."
  echo "Everything is encrypted with it, and nothing can recover it."
  echo "Stop with 'docker compose stop' in $DIR; the next start asks for the passphrase again."
}

die() {
  echo "install: $*" >&2
  exit 1
}

fetch() {
  curl -fsSL "$REPO_RAW/$1" -o "$1.tmp" && mv "$1.tmp" "$1" || die "could not download $1 from $REPO_RAW"
}

# The settings this machine needs, written once. Edit .env afterwards and run 'docker compose up -d'.
write_env() {
  {
    if [ "$(uname -s)" = Linux ]; then
      echo "INFERENCE_ENGINE=llama-cpp"
      echo "COMPOSE_FILE=compose.yaml:compose.linux.yaml"
    else
      echo "INFERENCE_ENGINE=omlx"
      model=$(detect_model)
      if [ -n "$model" ]; then echo "OMLX_MODEL=$model"; else echo "# OMLX_MODEL=  <- the model name your oMLX server serves"; fi
    fi
    zone=$(timezone)
    [ -n "$zone" ] && echo "PLACE_ZONE=$zone"
    location=$(ask "Where are you based, as a city? (the assistant is told this) ")
    if [ -n "$location" ]; then echo "PLACE_LOCATION=$location"; else echo "# PLACE_LOCATION=Amsterdam"; fi
  } >.env
}

# The first chat model the local oMLX server lists, if it is running without an API key.
detect_model() {
  curl -fsS -m 3 http://127.0.0.1:8000/v1/models 2>/dev/null |
    grep -o '"id": *"[^"]*"' | sed 's/.*: *"\(.*\)"/\1/' | grep -vi embedding | head -n 1 || true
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
