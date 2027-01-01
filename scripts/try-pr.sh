#!/usr/bin/env bash
# `make try PR=376` runs the demo of a pull request in a git worktree of its own, next to the main checkout.
# `make try-clean PR=376` removes that worktree, and only one that this script made. Runs on macOS's bash 3.2.
set -euo pipefail

command="$1" pr="${2:-}"
here=$(cd "$(dirname "$0")/.." && pwd)
main=$(git -C "$here" worktree list --porcelain | sed -n '1s/^worktree //p')
dir="$main-try-$pr"

die() { printf '%s\n' "$@" >&2; exit 1; }

# The worktree's own git folder holds two files: try-head, the commit this script checked out, which also marks the
# worktree as made here, and try-pid, the demo it started. Git deletes that folder together with the worktree.
made_here() {
  local top
  top=$(git -C "$1" rev-parse --show-toplevel 2>/dev/null) || return 1
  [[ "$top" == "$(cd "$1" && pwd -P)" && -f "$(git -C "$1" rev-parse --absolute-git-dir)/try-head" ]]
}

# Commits made in the worktree that no branch holds would be lost.
loose_commits() {
  [[ "$(git -C "$dir" rev-parse HEAD)" != "$(cat "$state/try-head")" \
    && -z "$(git -C "$dir" for-each-ref --count=1 --contains HEAD)" ]]
}

by_hand="To remove it anyway: git -C '$main' worktree remove --force '$dir'"

if [[ -z "$pr" && "$command" == clean ]]; then
  found=
  for d in "$main"-try-*; do
    made_here "$d" || continue
    found=yes
    printf '  make try-clean PR=%-6s %s in %s\n' "${d##*-try-}" "$(du -sh "$d" | cut -f1 | tr -d ' ')" "$d"
  done
  [[ -n "$found" ]] || echo "nothing to clean up"
  exit 0
fi
[[ "$pr" =~ ^[1-9][0-9]*$ ]] || die "give the number of the pull request: make try PR=376"

if [[ -e "$dir" ]]; then
  made_here "$dir" || die "$dir was not made by 'make try', so it stays as it is." "$by_hand"
  state=$(git -C "$dir" rev-parse --absolute-git-dir)
  ! loose_commits || die "$dir has commits that are on no branch. Keep them first: git -C '$dir' switch -c <name>"
fi

if [[ "$command" == clean ]]; then
  [[ -e "$dir" ]] || { echo "nothing to clean up for PR $pr"; exit 0; }
  pid=$(cat "$state/try-pid" 2>/dev/null || true)
  if [[ -n "$pid" && "$(ps -ww -p "$pid" -o args= 2>/dev/null)" == *"$dir"* ]]; then
    die "the demo of PR $pr is still running. Stop it with Ctrl+C first."
  fi
  # What the demo and its builds write. Anything else is somebody's work.
  other=$(git -C "$dir" status --porcelain --ignored --untracked-files=normal | grep -vE \
    '^!! (\.demo/|\.model|\.llama-router/|vendor/|target/|client/(node_modules|dist|src/generated)/|client/.*\.tsbuildinfo|(.*/)?\.DS_Store)$' || true)
  [[ -z "$other" ]] || die "$dir holds files that 'make try' did not make:" "$other" "Move them out first. $by_hand"
  git -C "$main" worktree remove "$dir"
  echo "==> removed $dir and its demo data"
  exit 0
fi

listens() { (exec 3<>"/dev/tcp/127.0.0.1/$1") 2>/dev/null; }

for port in "$DEMO_CLIENT_PORT" "$DEMO_PORT"; do
  listens "$port" || continue
  pid=$(lsof -nP -iTCP:"$port" -sTCP:LISTEN -t 2>/dev/null | head -1 || true)
  folder=$([[ -z "$pid" ]] || lsof -a -p "$pid" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p' || true)
  die "PR $pr was not started: port $port is in use${folder:+ by what runs in ${folder%/client}}." \
    "Stop that first, with Ctrl+C in its terminal${pid:+ or with: kill $pid}"
done

git -C "$main" fetch --quiet origin "refs/pull/$pr/head" || die "could not get PR $pr from GitHub"
head=$(git -C "$main" rev-parse FETCH_HEAD)
if [[ -e "$dir" ]]; then
  git -C "$dir" -c advice.detachedHead=false checkout --quiet --detach "$head"
else
  # --force: also when git still lists a worktree here whose folder was deleted by hand.
  git -C "$main" worktree add --quiet --force --detach "$dir" "$head"
  state=$(git -C "$dir" rev-parse --absolute-git-dir)
fi
echo "$head" > "$state/try-head"

for from in "$here" "$main"; do
  [[ -f "$dir/.model" || ! -f "$from/.model" ]] || cp "$from/.model" "$dir/.model"
  # The demo needs one secret, the model server's key. The rest of .env stays out of the pull request's reach.
  if [[ -z "${!MODEL_API_KEY_VAR:-}" && -f "$from/.env" ]]; then
    # shellcheck disable=SC1091
    key=$(set +eu; . "$from/.env" >/dev/null 2>&1; printf '%s' "${!MODEL_API_KEY_VAR:-}")
    [[ -z "$key" ]] || export "$MODEL_API_KEY_VAR=$key"
  fi
done

url=$(git -C "$main" remote get-url origin | sed -E 's|^git@([^:]+):|https://\1/|; s|\.git$||')
cat <<MSG
==> PR $pr at $(git -C "$dir" log -1 --format='%h %s')
    what to check:   $url/pull/$pr
    first build:     takes a few minutes; the address follows when the demo is up
    newest version:  Ctrl+C, then make try PR=$pr again; the demo data stays
    clean up:        Ctrl+C, then make try-clean PR=$pr
MSG
echo $$ > "$state/try-pid"
# Said once more when it is up, below the build output. Both ports were free above, so what answers is this demo.
(
  until listens "$DEMO_PORT" && listens "$DEMO_CLIENT_PORT"; do kill -0 $$ 2>/dev/null || exit 0; sleep 2; done
  printf '\n==> PR %s is up: http://127.0.0.1:%s\n\n' "$pr" "$DEMO_CLIENT_PORT"
) &
exec make --no-print-directory -C "$dir" demo
