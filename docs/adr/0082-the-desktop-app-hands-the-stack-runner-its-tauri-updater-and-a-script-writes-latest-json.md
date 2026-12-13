# The desktop app hands the stack runner its Tauri updater, and a script writes latest.json

Adds to ADR 0079 for the update of the packaged app.

## Context

- In a packaged app, Update installs the next release with the Tauri updater (ADR 0079). The `/desktop/update` and
  `/desktop/check` routes of the control endpoint in `pa-stack` stay the entry point, so the client does not change.
- `pa-stack` has no Tauri dependency (ADR 0060). The headless runner runs only from a checkout.
- The Tauri updater reads a `latest.json` from an endpoint in the app's config. The file names the version, the notes,
  the date, and for each platform the URL of the update and its signature. The Tauri bundler signs the AppImage into a
  `.sig` file, but it does not write `latest.json`.
- The updater installs only a newer version than the app's own. The app's version is the `version` in
  `tauri.conf.json`, and no commit bumps it (ADR 0079).
- The repository is private. A GitHub release asset of a private repository needs a token.

## Decision

The desktop app gives `Source::Packaged` an `Updater` of two functions: `check` says whether the release offers a newer
version, and `install` downloads and installs it and relaunches the app, and returns only when that fails. In a packaged
app, `check_for_updates` calls `check`, and Update stops the stack's processes but keeps the model server, as a
relaunch does, calls `install`, and starts the stack again when the install fails. Only the packaged app loads the
updater plugin, and only `tauri.appimage.conf.json` configures it, with `requireSignedVersion`. `make desktop-appimage
VERSION=X.Y.Z` builds the app with that version, and signs the AppImage when `TAURI_SIGNING_PRIVATE_KEY` is set.
`make desktop-latest-json` runs `scripts/release.py latest-json`, which copies the signed AppImage and its `.sig` under
a name without spaces, and writes `latest.json` beside them with the URL of the AppImage next to the endpoint's
`latest.json`. The endpoint is the `latest.json` of the latest GitHub release.

## Why

- Two functions are the smallest surface that keeps Tauri out of `pa-stack`. The headless runner has no packaged source,
  so it passes nothing.
- The relaunch keeps the model server, so the new version takes it over and the model stays loaded.
- A version from the build command needs no commit that bumps it.
- `scripts/release.py` already holds the release logic and its self-check. A URL next to the endpoint keeps the host of
  the releases in one line of `tauri.appimage.conf.json`.
- `requireSignedVersion` refuses an older signed AppImage that a changed `latest.json` announces as newer.

## Considered options

- **A trait in `pa-stack` that the desktop app implements.** Rejected. It has one implementation, and the two functions
  say the same in fewer lines.
- **The update downloaded before the stack stops.** Rejected for now. It needs a third function, and an AppImage
  download is short next to the model.
- **The `tauri-action` GitHub Action, which writes `latest.json`.** Rejected. It builds the app as well and puts the
  build in the action's hands.

## Consequences

- The release workflow uploads the files of `make desktop-latest-json` when a job before it built them. The AppImage
  build in CI calls the target with the version and the release notes.
- Until the releases are readable without a token, a check in an app outside the team fails, and Update reports it.
  Moving the releases to a public repository or another host changes the endpoint in `tauri.appimage.conf.json`.
- The URL in `latest.json` points at the latest release. An app that reads `latest.json` just before a new release
  appears fails its download and tries again at the next check.
- The public key in `tauri.appimage.conf.json` is a placeholder until the owner of the key puts in the real one.
  `make desktop-appimage` refuses to sign while it is a placeholder.
- We open this decision again for a second platform, or when Update needs download progress.
