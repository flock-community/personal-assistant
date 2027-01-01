#!/usr/bin/env bash
# Moves this checkout to a release (ADR 0091): the newest vX.Y.Z tag on origin, the tag given as $1, or with
# `latest` the newest commit on main, or with `test-drive` the branch that holds Pull Requests before they are merged.
set -euo pipefail

wanted="${1:-}"
git fetch --quiet --tags origin

# The commit a test drive checked out, and the one it left. Any other HEAD is not on a test drive.
left=""
if [[ -f .test-drive && "$(sed -n 1p .test-drive)" == "$(git rev-parse HEAD)" ]]; then
  left=$(sed -n 2p .test-drive)
fi

# Going back to an older version would run an older backend on a database that newer migrations changed.
# A test drive is the exception: its branch is made again each time, and scripts/test-drive.sh looks after the database.
stay_if_contained() {
  if [[ -z "$left" ]] && git merge-base --is-ancestor "$1" HEAD; then
    echo "==> this checkout already contains $2"
    exit 0
  fi
}

if [[ "$wanted" == latest ]]; then
  ref=refs/remotes/origin/main
  git rev-parse --quiet --verify "$ref^{commit}" >/dev/null || { echo "no branch main on origin"; exit 1; }
  release="main ($(git rev-parse --short "$ref"))"
  stay_if_contained "$ref" "$release"
elif [[ "$wanted" == test-drive ]]; then
  ref=refs/remotes/origin/test-drive
  git rev-parse --quiet --verify "$ref^{commit}" >/dev/null || { echo "no branch test-drive on origin"; exit 1; }
  release="the test drive ($(git rev-parse --short "$ref"))"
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
  # Back from a test drive, Stable is never older than what the user ran before it.
  if [[ -n "$left" ]] && ! git merge-base --is-ancestor "$left" "$ref"; then
    ref="$left"
    release="the version from before the test drive ($(git rev-parse --short "$left"))"
  fi
fi

if [[ -n "$(git status --porcelain --untracked-files=no)" ]]; then
  echo "this checkout has uncommitted changes, so it stays where it is -- commit them, or run the assistant from a checkout of its own ('make stable-checkout')"
  exit 1
fi

before=$(git rev-parse HEAD)
branch=$(git symbolic-ref --quiet --short HEAD || true)
git -c advice.detachedHead=false checkout --detach "$ref"
if [[ "$wanted" == test-drive ]]; then
  printf '%s\n' "$(git rev-parse HEAD)" "${left:-$before}" > .test-drive
else
  rm -f .test-drive
fi
echo "==> on $release${branch:+ (was on $branch: 'git switch $branch' goes back)}"
