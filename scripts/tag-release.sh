#!/usr/bin/env bash
# Tags origin/main as release $1 and pushes the tag (ADR 0091).
set -euo pipefail

release="${1:-}"
[[ "$release" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "usage: make tag-release RELEASE=v1.2.3"; exit 1; }
git fetch --quiet --tags origin

last=$(git tag --list 'v*' --sort=-v:refname | awk '/^v[0-9]+\.[0-9]+\.[0-9]+$/ && !found { print; found = 1 }')
if [[ -n "$last" ]]; then
  newest=$(printf '%s\n' "$last" "$release" | sort -V | tail -n 1)
  [[ "$release" != "$last" && "$newest" == "$release" ]] || { echo "$release is not newer than $last"; exit 1; }
  notes=$(git log --no-merges --format='- %s' "refs/tags/$last..origin/main")
  [[ -n "$notes" ]] || { echo "origin/main has nothing new since $last"; exit 1; }
else
  notes="The first release."
fi

git tag -a --cleanup=verbatim "$release" -m "$release" -m "$notes" origin/main
git push origin "refs/tags/$release" || { git tag -d "$release"; exit 1; }
printf '==> released %s at %s\n%s\n' "$release" "$(git rev-parse --short origin/main)" "$notes"
