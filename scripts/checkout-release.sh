#!/usr/bin/env bash
# Moves this checkout to a release (ADR 0091): the newest vX.Y.Z tag on origin, the tag given as $1, or with
# `latest` the newest commit on main.
set -euo pipefail

wanted="${1:-}"
git fetch --quiet --tags origin

# Going back to an older version would run an older backend on a database that newer migrations changed.
stay_if_contained() {
  if git merge-base --is-ancestor "$1" HEAD; then
    echo "==> this checkout already contains $2"
    exit 0
  fi
}

if [[ "$wanted" == latest ]]; then
  ref=refs/remotes/origin/main
  git rev-parse --quiet --verify "$ref^{commit}" >/dev/null || { echo "no branch main on origin"; exit 1; }
  release="main ($(git rev-parse --short "$ref"))"
  stay_if_contained "$ref" "$release"
elif [[ -n "$wanted" ]]; then
  release="$wanted"
  ref="refs/tags/$release"
  git rev-parse --quiet --verify "$ref^{commit}" >/dev/null || { echo "no tag $release on origin"; exit 1; }
else
  release=$(git tag --list 'v*' --sort=-v:refname | awk '/^v[0-9]+\.[0-9]+\.[0-9]+$/ && !found { print; found = 1 }')
  [[ -n "$release" ]] || { echo "no release yet -- make one with 'make tag-release RELEASE=v0.1.0'"; exit 1; }
  ref="refs/tags/$release"
  stay_if_contained "$ref" "$release"
fi

if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
  echo "this checkout has uncommitted changes, so it stays where it is -- commit them, or run the assistant from a checkout of its own ('make stable-checkout')"
  exit 1
fi

branch=$(git symbolic-ref --quiet --short HEAD || true)
git -c advice.detachedHead=false checkout --detach "$ref"
echo "==> on $release${branch:+ (was on $branch: 'git switch $branch' goes back)}"
