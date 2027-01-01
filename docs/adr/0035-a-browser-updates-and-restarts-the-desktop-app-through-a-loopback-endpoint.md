# A browser updates and restarts the desktop app through a loopback endpoint

Amends ADR 0029. Since 2027-01-01 Restart is on the settings page and only Update is in the header, which a phone has
little room for.

## Context

- The desktop app runs the stack and shows the client. The client's header has an Update button and, after `make
  desktop`, a Restart button. Until now both called Tauri commands, which only the app's window can call.
- The phone and a browser on the desk reach the same client through `vite preview` on 4173, which `tailscale serve`
  fronts. They cannot call Tauri commands.
- `vite preview` proxies paths to the backend. The app starts `vite preview` and sets its environment.
- An update stops and starts `vite preview` with the rest of the stack, so a page served by it loses its server while
  the update runs.
- A check for updates that found nothing, or failed, showed nothing. A failed `git fetch` was counted as no update and
  was not logged.

## Decision

The app serves a small HTTP endpoint on `127.0.0.1:4174`: `GET /desktop/state` (update available, relaunch pending,
the step running now), `POST /desktop/check`, `POST /desktop/update` and `POST /desktop/relaunch`. The app starts
`vite preview` with `DESKTOP_URL`, and `vite preview` proxies `/desktop` to it. The client uses this endpoint in the
window and in a browser, and the Tauri commands for Update and Restart are removed. A POST needs the header
`x-desktop-control: 1`. A check answers `available`, `current`, `failed` or `busy`, the client shows the answer, and a
failed fetch goes to the log with git's message. While a check, an update or a relaunch runs, an indeterminate progress
bar runs around the button's outline. When an update or a relaunch the client started is over, the client reloads.

## Why

- One path serves the window and the browser, so the two cannot drift.
- The phone already reaches only `vite preview`. A proxy path adds no port to `tailscale serve`.
- A custom header makes a cross-origin POST need a CORS preflight, which the endpoint never allows. A page of another
  site cannot start an update.
- The client cannot know how far an update is, so the progress bar is indeterminate. It shows only while work runs.

## Considered options

- **Endpoints on the backend.** Rejected. The backend is one of the processes an update stops and rebuilds, and it does
  not own the stack.
- **Keep the Tauri commands for the window and add HTTP for the browser.** Rejected. Two paths for one button.

## Consequences

- Anyone who reaches the client can update and restart the stack. That is the same reach as the API, which holds the
  user's data.
- A `vite preview` that the app did not start (a reused client, or one started by hand) has no `DESKTOP_URL`. It
  proxies `/desktop` to the app's fixed control port (`127.0.0.1:14174`) all the same, and answers 404 while nothing
  listens there, so the buttons show whoever started the client.
- Port 4174 must be free. When it is not, the app logs it and the buttons stay hidden in the window and the browser.
