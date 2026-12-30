#!/usr/bin/env bash
# SessionEnd hook: best-effort `cargo clean` at the root of the session's worktree when its Claude session ends, so
# finished worktrees do not keep 15-27 GB of build output. Skips the main checkout: its ./target/release holds the
# binary `make assistant` runs, and every session there would otherwise start from a cold build.
set -u
input=$(cat)

cwd=$(jq -r '.cwd // empty' <<<"$input")
root=$(git -C "$cwd" rev-parse --show-toplevel 2>/dev/null) || exit 0
# A linked worktree has its own git dir; the main checkout's git dir is the shared one.
[ "$(git -C "$root" rev-parse --absolute-git-dir)" = "$(git -C "$root" rev-parse --path-format=absolute --git-common-dir)" ] && exit 0

# Detached, so the session can exit; cleaning ~25 GB takes a while. The desktop app is a workspace of its own.
log="${TMPDIR:-/tmp}/pa-worktree-clean.log"
cd "$root" && nohup env PATH="/opt/homebrew/bin:$HOME/.cargo/bin:$PATH" bash -c '
  echo "$(date "+%F %T") cleaning $PWD"
  for manifest in Cargo.toml desktop/src-tauri/Cargo.toml; do
    [ -d "$(dirname "$manifest")/target" ] && cargo clean --manifest-path "$manifest"
  done' >>"$log" 2>&1 </dev/null &
exit 0
