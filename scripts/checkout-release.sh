#!/usr/bin/env bash
# Moves this checkout to a release (ADR 0091): the newest vX.Y.Z tag on origin, or the tag given as $1.
set -euo pipefail

wanted="${1:-}"
git fetch --quiet --tags origin

if [[ -n "$wanted" ]]; then
  release="$wanted"
  git rev-parse --quiet --verify "refs/tags/$release^{commit}" >/dev/null || { echo "no tag $release on origin"; exit 1; }
else
  release=$(git tag --list 'v*' --sort=-v:refname | awk '/^v[0-9]+\.[0-9]+\.[0-9]+$/ && !found { print; found = 1 }')
  [[ -n "$release" ]] || { echo "no release yet -- make one with 'make tag-release RELEASE=v0.1.0'"; exit 1; }
  # Going back to an older release would run an older backend on a database that newer migrations changed.
  if git merge-base --is-ancestor "refs/tags/$release" HEAD; then
    echo "==> this checkout already contains $release"
    exit 0
  fi
fi

if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
  echo "this checkout has uncommitted changes, so it stays where it is -- commit them, or run the assistant from a checkout of its own ('make stable-checkout')"
  exit 1
fi

branch=$(git symbolic-ref --quiet --short HEAD || true)
git -c advice.detachedHead=false checkout --detach "refs/tags/$release"
echo "==> on $release${branch:+ (was on $branch: 'git switch $branch' goes back)}"
