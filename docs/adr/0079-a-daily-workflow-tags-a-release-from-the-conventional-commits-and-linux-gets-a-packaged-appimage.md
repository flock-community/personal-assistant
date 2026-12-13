# A daily workflow tags a release from the conventional commits, and Linux gets a packaged AppImage

Amends ADR 0029 and ADR 0035 for packaged builds.

## Context

- The assistant runs only for people who build it. `install.sh` needs a Rust toolchain, Node and `make`. The desktop
  app runs the stack from a checkout, and its Update runs `git pull` and rebuilds (ADR 0029, ADR 0035).
- People outside the team will try the assistant. They have no toolchain.
- The commits on `main` follow conventional commits: `feat`, `fix`, `perf`, `docs`, `refactor` and others, with `!`
  or a `BREAKING CHANGE` footer for a breaking change.
- CI runs `make check` for the Rust side. Nothing in CI checks `client/`.
- A Linux build of Tauri runs in CI without a developer account, signing or notarization. A macOS build for other
  people needs all three.
- The model server and the model are large, depend on the hardware and have their own release cycle. llama.cpp
  publishes prebuilt `llama-server` binaries for CPU and Vulkan.

## Decision

A tag `vX.Y.Z` is a release. The `release` workflow runs each day and on demand. When the commits on `main` since the
last `v*` tag hold a `feat`, `fix` or `perf`, it runs `make check` and `npm run check`, and when both pass it pushes an
annotated tag and creates a GitHub Release. A breaking change bumps the major version, a `feat` the minor and a `fix`
or `perf` the patch. The tag message and the release notes list the `feat`, `fix` and `perf` commits under Features,
Fixes and Performance, and a breaking commit of another type under Breaking changes. The first release is `0.1.0`. No commit bumps a version: a build takes its version from the tag.

The release carries a packaged Linux desktop app, an AppImage, built on Ubuntu 22.04. The packaged app holds the
`personal-assistant` and `connector-gmail` binaries as Tauri sidecars and the built client, and runs no `make`,
`npm` or `git`. It keeps its data, config, logs and database key file in the XDG folders. It downloads a pinned
prebuilt `llama-server` (CPU or Vulkan) and a model on its first run, and checks each against its hash. Its Update
uses the Tauri updater, with a signing key of its own and a signed `latest.json` in the release. Gmail stays an OAuth
app in Google's testing mode, with outside testers added by hand. SearXNG is off in the packaged app.

## Why

- A release made from green CI by automation needs no one to manage it.
- The conventional commits already say what changed and how much. They give the version and the notes.
- A daily schedule batches merges, so an installed app gets at most one update a day.
- A version taken from the tag needs no bot that pushes to `main`.
- An AppImage runs on most distributions without an install, and the Tauri updater can replace it. A build on the
  oldest supported Ubuntu runs on older glibc versions too.
- A model server and a model downloaded on the first run keep the AppImage small and fit the hardware.

## Considered options

- **A release on each merge.** Rejected. An installed app would update several times a day.
- **A version bump commit per release.** Rejected. A bot would push to `main`, and the commit would add nothing the tag
  does not hold.
- **A release made by hand.** Rejected. Someone must remember it, and it drifts from what is on `main`.
- **llama.cpp built from source, or with CUDA.** Rejected. The build needs a toolchain the user does not have, and a
  CUDA build is large and fits only some machines.
- **A `.deb` next to the AppImage.** Rejected for now. The Tauri updater cannot replace it.

## Consequences

- The `release` workflow tags a release from the next day on. Until the packaged app exists, a release holds the
  notes only.
- A commit subject that is not a conventional commit is left out of the notes.
- A day on which `make check` or `npm run check` fails makes no release. The next day tries again.
- For the packaged app, ADR 0029 and ADR 0035 hold with these changes: the app does not need a checkout, and Update
  installs the next release with the Tauri updater. The `/desktop/update` route stays the entry point, so the client's
  Update button does not change. A build from a checkout keeps `git pull` and `make desktop-update`.
- The updater's private key is a GitHub secret. Whoever holds it can ship code to every installed app.
- We open this decision again for a macOS release, or when an installed app needs more than one update a day.
