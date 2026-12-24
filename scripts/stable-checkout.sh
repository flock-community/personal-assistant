#!/usr/bin/env bash
# Clones the newest release into $1, apart from the checkout you develop in, with this checkout's settings (ADR 0091).
set -euo pipefail

dir="$1"
[[ ! -e "$dir" ]] || { echo "$dir exists already -- 'make desktop-update' in it moves it to the newest release"; exit 1; }
here=$(cd "$(dirname "$0")/.." && pwd)
git fetch --quiet --tags origin
[[ -n "$(git tag --list 'v*' | grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$')" ]] \
  || { echo "no release yet -- make one with 'make tag-release RELEASE=v0.1.0'"; exit 1; }

git clone --quiet "$(git remote get-url origin)" "$dir"
release=$(git -C "$dir" tag --list 'v*' --sort=-v:refname | awk '/^v[0-9]+\.[0-9]+\.[0-9]+$/ && !found { print; found = 1 }')
git -C "$dir" -c advice.detachedHead=false checkout --quiet --detach "refs/tags/$release"
for f in .env config.toml .model; do
  [[ ! -f "$here/$f" ]] || cp -p "$here/$f" "$dir/$f"
done
echo "==> $release is in $dir. Quit the running assistant, then start it from there: 'make desktop-install', 'make stack' or 'make assistant'."
