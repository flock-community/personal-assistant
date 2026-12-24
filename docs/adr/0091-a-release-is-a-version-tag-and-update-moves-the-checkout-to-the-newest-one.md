# A release is a version tag, and Update moves the checkout to the newest one

Amends ADR 0029 and ADR 0060.

## Context

- Update ran `git pull --ff-only` on the branch that was checked out (ADR 0029). Each merge to `main` was an update,
  and a checkout on a feature branch updated from that branch or failed.
- The user develops and runs their own assistant on one machine. A branch checked out for development changed what the
  next start of the assistant built.
- The assistant runs from sources on macOS and Linux. There are no built artefacts to publish.
- Migrations are append-only (ADR 0016). An older backend does not know the schema a newer one left.

## Decision

An annotated tag `vX.Y.Z` on `main` is a release. `make tag-release RELEASE=vX.Y.Z` tags `origin/main` and pushes the
tag. `make desktop-update` fetches the tags of `origin`, checks out the newest release as a detached HEAD and builds
it. Update is available when the checkout does not contain the newest release. `make stable-checkout` clones the
newest release into a folder of its own and copies `.env`, `config.toml` and `.model` to it. The user runs their
assistant from that folder and develops in another one.

## Why

- A tag names one commit. The branch that is checked out does not change what Update installs.
- A person chooses when `main` is good enough to release.
- Two checkouts keep a development build away from the assistant's build. `make dev` has its own ports and database.
- Tags need no artefacts, signing key or release pipeline.

## Considered options

- **GitHub Releases with built artefacts.** Rejected for now. Each platform needs a build of its own.
- **A `stable` branch.** Rejected. It moves, so it does not name a version to go back to.
- **A git worktree for the stable checkout.** Rejected. It shares its tags and refs with the development checkout, so
  a local tag there would become an update.

## Consequences

- Without a release, Update finds nothing and `make desktop-update` stops with a message.
- A checkout that contains the newest release stays where it is, also when it is ahead of it. Update does not go back.
- `make desktop-update RELEASE=vX.Y.Z` checks out that tag, also an older one. An older backend may not open a
  database that a newer one migrated.
- Update stops when tracked files have uncommitted changes. Commits on a branch stay on the branch.
- A tag with another form, such as `v0.2.0-rc.1`, is not a release. Update ignores it.
- `make tag-release` does not run the checks. Whoever releases looks at CI for `main` first.
- The stable checkout has a copy of `.env`, with its secrets, and of the settings. A change in one checkout does not
  reach the other.
- On macOS `make desktop-install` moves the app to `/Applications` and leaves no copy in `target/`. The app runs the
  stack of the checkout that built it, so the user installs it from the stable checkout.
- We open this decision again when the app is given to people who do not build it.
