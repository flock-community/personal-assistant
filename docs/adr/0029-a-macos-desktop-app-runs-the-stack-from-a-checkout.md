# A macOS desktop app runs the stack from a checkout and shows the PWA client

Amends ADR 0009.

## Context

- At the desk, the user runs the model server with `make serve` and their own assistant with `make assistant` (a release
  build on 8080, its database outside the checkout), each in a terminal. Closing a terminal stops it.
- ADR 0009 rejected native packaging for v0. It weighed native clients for the capture entry points on iOS, which need
  Swift, Xcode and a paid developer account. A desktop shell gives no capture entry point, and the phone keeps the
  PWA.
- The desk machine is an Apple Silicon Mac (ADR 0005). The model server is oMLX. The backend is a Rust workspace
  (ADR 0027).
- The client uses relative paths. `vite preview` serves the built client and proxies the API paths and the reply
  stream to the backend. `server.trusted_origins` trusts `http://127.0.0.1:[*]`.
- Tauri 2 builds a macOS app from a Rust crate with the system WebView (WKWebView). Its Linux build needs WebKitGTK.
- A GUI app on macOS starts with the minimal environment of launchd. It does not read the shell profile, so cargo,
  npm, brew and omlx are not on its PATH.
- Distribution to other people needs a Developer ID, notarization and an update server. The only user builds the
  app from the checkout.

## Decision

A Tauri 2 app in `desktop/` runs the whole stack from a local checkout of this repository and shows the client in its
window. It starts the model server with `make serve`, then the user's own assistant with `make assistant`, then
`vite preview` of `client/dist` with `BACKEND_URL` on 8080, each in a process
group of its own and with the environment of the user's login shell. It shows a status view until the client answers,
and stops every process group it started when it quits. Its Update menu item runs `make desktop-update`
(`git pull --ff-only`, then the release build of the backend and the Gmail Connector, then the client build), and
restarts the stack. The client is the same PWA code and speaks the same HTTP contract (ADR 0026). The app is not
signed, notarized or distributed.

## Why

- The Makefile already holds the platform logic: the engine, the model choice in `.model`, the embedding model,
  `.env`, the Gmail Connector and `BACKEND_ENV`. The app calls the same targets, so the two ways to start cannot drift.
- `vite preview` is what the phone already reaches through `tailscale serve`. The window loads an origin the backend
  trusts, and the backend does not change.
- Release binaries start in a second. `cargo run` would compile at launch when the sources changed.
- An update from the checkout needs no release pipeline, no signing key and no update server.
- The window is one more client of the contract. ADR 0009 named the contract as foundation; this shows it holds a
  third time.

## Considered options

- **Tauri's updater with signed releases.** Rejected. It needs a signing key, a release pipeline and a server for one
  user who already has the checkout and the toolchain.
- **The client bundled into the app, served from the app's own scheme.** Rejected. The backend would need a CORS
  policy and a trusted origin for `tauri://localhost`, and the app would need a build of its own for each client
  change.
- **Electron.** Rejected. It ships a browser engine of its own, and the toolchain is Rust and Node already.
- **The desktop crate in the Cargo workspace.** Rejected. `make check` on Linux in CI would need WebKitGTK. The crate
  is excluded from the workspace and has its own `Cargo.lock`.

## Consequences

- `make desktop` builds the app. The app finds the checkout it was built from, or `repo_path` in
  `~/Library/Application Support/community.flock.personal-assistant/config.toml`.
- The first start needs `.model`. The app does not choose a model: `make serve` in a terminal does that once.
- A model server, backend or client that already answers on its port is used, not started again, and is not stopped
  when the app quits. A port that is open but does not answer within 30 seconds stops the start with a message.
- Each start rebuilds the client when its sources changed, so a `git pull` outside the app does not leave an old client
  in front of a new backend.
- A link to another site opens in the browser, so the window stays on the client.
- When a process the app started stops, the app stops the others and shows the status view with a Restart action.
  The output of every process goes to `~/Library/Logs/community.flock.personal-assistant/stack.log`. The backend logs
  ids, counts and timings only; the file is on the user's machine, inside the Custody Boundary.
- The service worker is not registered in the app. The Capture Buffer stays in the app's IndexedDB.
- Update rebuilds the stack, not the app. A change in `desktop/` needs `make desktop` again.
- The app runs the user's own assistant, not the development backend on 8090, so it holds the user's real data. The
  Makefile has four new targets: `desktop`, `desktop-dev`, `desktop-client` and `desktop-update`.
- **Throwaway:** the desktop app, like the PWA in ADR 0009. **Foundation:** nothing new.
- We open this decision again if the app is given to someone who does not build it from a checkout.
