# The stack runner serves the client of a packaged app and proxies the API

Amends ADR 0029 for packaged builds.

## Context

- A packaged app has no Node, so it cannot run `vite preview` (ADR 0079).
- `vite preview` serves `client/dist` on 14173. It proxies the API paths in `client/dev/api-prefixes.ts` and the reply
  stream's WebSocket to the backend on 18080, and `/desktop` to the control endpoint on 14174 (ADR 0035).
- The window, a browser on the desk and the phone through `tailscale serve` reach the client on one origin. The backend
  trusts `http://127.0.0.1:[*]`.
- The control endpoint in `pa-stack` is a small HTTP server on the standard library, with a thread per connection.

## Decision

In a packaged app, `pa-stack` serves the client on `127.0.0.1:14173` from a thread of its own, with the standard
library. It serves the files of the bundled `client/dist`, and `index.html` for any other path. It sends a request on
an API path to the backend and a request on `/desktop` to the control endpoint: it writes the request head with
`Connection: close`, or as it is for a WebSocket upgrade, and copies the bytes both ways until a side closes. The
runner's list of API paths is checked against `client/dev/api-prefixes.ts` by a test. A checkout keeps `vite preview`.

## Why

- The client keeps the origin, the paths and the WebSocket it has with `vite preview`, so the client, the backend and
  `tailscale serve` do not change.
- A proxy at the TCP level passes the reply stream's WebSocket without a WebSocket library.
- The standard library adds no dependency, and the control endpoint already works this way.

## Considered options

- **The backend serves the client.** Rejected. The backend would serve files and know about the desktop control
  endpoint, and an update stops it (ADR 0035).
- **An HTTP library such as hyper or axum in `pa-stack`.** Rejected. One user on loopback needs no more than a
  connection per request.
- **The client served from the app's own scheme.** Rejected for the reasons in ADR 0029.

## Consequences

- Each request has a connection of its own. The browser does not keep a connection alive to the client port.
- The client server runs as long as the app. A restart of the stack finds it answering and keeps it.
- A client route whose first segment is an API path goes to the backend, as in `vite preview`.
- We open this decision again when the client server needs keep-alive, compression or caching.
