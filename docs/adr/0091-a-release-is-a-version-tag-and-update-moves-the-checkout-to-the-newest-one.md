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

## Amendment: the user can follow `main` instead of the releases (2026-12-24)

Some users want a change before it is in a release. Settings now has an update channel:

- **Stable** is the default. Update moves the checkout to the newest release, as decided above.
- **Latest** moves the checkout to the newest commit on `main`.

The stack runner keeps the channel in `.update-channel`, beside `.model` in the checkout. The runner looks for updates
also when the backend is down, so the channel is not a Harness Setting. A missing file or an unknown value is Stable.
The control endpoint gives the channel and the version in its state. `POST /desktop/channel/stable` and
`POST /desktop/channel/latest` change the channel. `make desktop-update` reads the same file.
`UPDATE_CHANNEL=latest` replaces the file for one run, and `RELEASE=` replaces both.

Update does not go back in either channel. After a change from Latest to Stable, the checkout stays where it is until
there is a release that it does not contain. An older backend may not open a database that a newer one migrated.

The version is the newest release that the running commit contains, and the number of commits after it:
`v0.1.0 + 12 commits`. Without a release it is the short commit.

We rejected these options:

- **A third channel for `-rc` tags.** Latest gives the same changes without more release work.
- **A channel for a feature branch.** Its migrations may never come to `main`. Use a development checkout with its own
  database.

Consequences:

- A user of Latest runs each merge to `main` on their own data. CI does not run the client's browser tests.
- `make stable-checkout` does not copy the channel, so a new stable checkout follows the releases.
- Update does not rebuild the desktop app. An app from before this change has no channel, and Settings does not show
  the section until the user runs `make desktop-install` again.

## Amendment: the user can test drive changes before they are merged (2027-01-01)

The amendment of 2026-12-24 rejected a channel for a feature branch, because its migrations may never come to `main`.
The user wants to live with a change on their own data before they merge it. A development checkout has other data, so
it does not show that. We now add the channel **Test drive** and protect the database:

- Test drive moves the checkout to the branch `test-drive` on `origin`: `main` with Pull Requests that are not merged.
  A person makes the branch again from `main` when a Pull Request changes, is merged or is dropped, and force-pushes it.
- `scripts/checkout-release.sh` writes `.test-drive` in the checkout: the commit of the test drive and the commit before
  it. On a test drive, Update moves to the version of the channel also when the checkout contains it. The way back to
  Stable is the newest release, or the commit before the test drive when that is newer.
- `make assistant` runs `scripts/test-drive.sh prepare` before the backend starts. At the start of a test drive it copies
  the database to `test-drive/before.db` beside it, still encrypted with the same key. It notes each migration that runs.
- On the way back, the database stays when each of those migrations is in the next version with the same text. If not,
  the copy goes back and the replaced database stays as `test-drive/left.db`. Settings says so, and Update asks first.
- When the branch has another text for a migration that ran, the copy goes back too, and the test drive goes on with it.

We rejected these options:

- **A test drive on a copy of the data.** All that the user did in it is lost, so nobody uses it for more than a minute.
- **Keep a database with a migration that `main` does not have.** The backend skips a migration number that it applied.
  When `main` gets another migration with that number, it never runs and nothing says so.

Consequences:

- Only the database goes back. Notebook pages, Vault notes and changes sent to a Connector stay.
- An Erase of one Fact does not reach the two copies. Erase Everything deletes both, and there is no way back after it
  when the migrations do not fit: the database then stays as it is, with a warning in the log. `before.db` goes when the
  test drive ends, and `left.db` when the next one starts.
- The version a user goes back to must have `scripts/test-drive.sh`. An older one does not put the copy back.
- Each person who can push to the repository can change what a test drive runs, as with a branch of their own.
- An app from before this change does not offer Test drive until `make desktop-install` runs again.
