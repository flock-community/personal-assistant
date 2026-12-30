# A headless runner runs the stack without the desktop app

Amends ADR 0029 and ADR 0035.

## Context

- The desktop app runs the stack: the model server, the user's own assistant and `vite preview` of the client
  (ADR 0029). Its control endpoint on `127.0.0.1:14174` gives the client's Update and Restart buttons to the window
  and to a browser (ADR 0035).
- Some machines run the assistant with no desktop session: a server that the user reaches only through a browser over
  `tailscale serve`. There the stack starts by hand or from a service, and the client shows no Update or Restart,
  because nothing answers on the control port.
- The code that runs the stack and the control endpoint does not use Tauri. Only the relaunch and the "relaunch
  pending" state of the control endpoint used the Tauri app.
- Tauri on Linux needs WebKitGTK to build. CI runs `make check` on Linux without it, so the desktop crate is outside
  the Cargo workspace (ADR 0029).
- `vite preview` proxies `/desktop` to `127.0.0.1:14174`, also when the desktop app did not start it (ADR 0035).

## Decision

The stack runner and the control endpoint move from `desktop/` to the workspace crate `crates/stack` (`pa-stack`),
which has no Tauri dependency. The desktop app depends on it and behaves as before. The control endpoint asks a `Host`
whether a relaunch is pending and how to relaunch. The crate has a binary, `pa-stack`, that runs the stack and the
control endpoint with no window and writes its log to stderr and to
`$XDG_STATE_HOME/personal-assistant-stack/stack.log`. `make stack` builds and runs it. SIGINT, SIGTERM and SIGHUP stop
the stack. `POST /desktop/relaunch` replaces the process with its binary on disk. When the binary was rebuilt since
the start and no step runs, the runner relaunches itself. In a relaunch the model server keeps running and the new
runner takes it over. `make desktop-update` also builds `pa-stack`.

## Why

- One runner serves the desktop app and the headless machine, so the two cannot drift.
- A crate in the workspace builds and is tested by `make check` without WebKitGTK.
- A headless runner has no one to choose Restart after an update. The update rebuilds the runner first and restarts
  the stack after, so the runner relaunches itself once the step ends.
- A relaunch with `exec` keeps the process id, so a terminal or a service manager keeps the runner.
- The client needs no change: it shows the buttons whenever `/desktop/state` answers.

## Considered options

- **A `--headless` flag on the desktop app.** Rejected. The binary would still need WebKitGTK to build and to start.
- **Update and Restart endpoints on the backend.** Rejected for the reason in ADR 0035: an update stops and rebuilds
  the backend.
- **A systemd unit that restarts the runner after an update.** Rejected. It works only under systemd, not in a
  terminal.

## Consequences

- Anyone who reaches the client can make the machine pull origin's branch, build it and run it. The
  `x-desktop-control` header blocks requests from pages of another site only. A device on the tailnet, or a process on
  the machine, can send the header. This is the same reach as the desktop app and as the API, which holds the user's
  data.
- The ports stay fixed: 8000, 18080, 14173 and 14174. The headless runner and the desktop app cannot run on one
  machine at the same time. The second one uses the services that answer and logs that the control port is in use.
- The egress test of the backend (`crates/app/tests/egress.rs`) leaves `crates/stack` out, as it leaves out the
  terminal client. The runner starts processes and opens loopback connections by design, and no backend crate depends
  on it.
- The headless runner keeps its log and its note of a kept model server apart from the desktop app's.
- A model server that a relaunch kept stays a child of the runner's process.
- The runner's binary path comes from the build: `make stack` runs `target/release/pa-stack` of the checkout it runs.
