# A terminal client in Rust speaks the same HTTP contract as the PWA

## Context

- The user spars at a desk, in a terminal, on the machine that runs the backend. The PWA (ADR 0009) needs a browser tab.
- ADR 0009 names the HTTP contract as foundation, which a later client speaks without change.
- maat, a sibling project, has a terminal client in Rust on ratatui. Its layout, key bindings and markdown rendering
  carry over.
- Wirespec has no Rust emitter. The contract is `server/src/main/wirespec/session.ws`.
- Replies stream over a WebSocket at `/sessions/{id}/stream` (docs/spec/streaming.md). The server checks the Origin
  header against `streaming.allowed-origins`. A client that is not a browser sends no Origin header, and the server
  accepts the handshake.
- The backend listens on loopback only and has no authentication.

## Decision

A second client lives in `crates/tui/`: a Rust crate on ratatui, crossterm, tokio, reqwest and tokio-tungstenite. It
uses the endpoints of `session.ws` and the reply stream, and nothing else. The backend does not change for it. Its wire
types are written by hand in `crates/tui/src/api.rs`.

## Why

- The contract is the foundation. A second client that uses it without backend changes shows that it holds.
- The structure of maat's client (state, view, driver, input) is tested and ports with small changes.
- A terminal client on the backend's machine adds no new network path.

## Considered options

- **A Kotlin terminal client in the server's Gradle build.** Rejected. The JVM start time is long for a tool the user
  opens many times a day. The JVM has no terminal UI library at the level of ratatui.
- **Generate the Rust types from Wirespec.** Rejected. Wirespec has no Rust emitter. Seven endpoints and one channel are
  few enough to write by hand.

## Consequences

- **Throwaway:** the terminal client, the same as the PWA in ADR 0009. **Foundation:** nothing new.
- **No Capture Buffer.** A Message that the backend does not acknowledge goes back into the prompt. It is not stored on
  the device. The terminal client is for the desk, where the backend is reachable.
- **Hand-written types.** A change to `session.ws` needs the same change in `crates/tui/src/api.rs`. Its tests parse
  the wire shapes and catch a field that is renamed in one place.
- **Live text needs `ws://`.** The client opens the reply stream only for an `http://` backend URL. Behind `tailscale
  serve` (`https://`), replies arrive by the poll, without live text or meters.
- **The terminal holds Personal Data on screen and in its scrollback** until the user closes it. This is the same
  exposure as a browser tab.
- The repository now has a third toolchain: Rust beside the JDK and Node. `make tui` builds and runs the client.

## Amendment: the backend is Rust too (ADR 0027)

The contract is `contract/session.ws`. The backend is now a Rust workspace as well, at the repository root. The
terminal client is a member of that workspace (`crates/tui`) and still writes the wire types out by hand: it does not
depend on the backend crates, so the two can change apart.

## Amendment: Wirespec 0.23.11 has a Rust emitter (2026-11-22, PER-178)

Wirespec has a Rust emitter since 0.23.11. `make generate-rust` writes its output to `crates/contract` (`pa-contract`),
checked in. Rust uses a generated type only where it reads JSON: the terminal client's views and the backend's request
bodies that have no union. Responses the backend writes, `Message`, `Session` and the request batch stay hand-written,
because the emitter tags unions with a `type` field and sends an absent optional field as null, which the wire does not
do. The `wirespec_wire` tests in `crates/adapters/tests/http_api.rs` pin both mismatches.

## Amendment: Wirespec 0.23.12 leaves unions untagged (2026-11-22)

Since 0.23.12 the emitter writes `Message` as an untagged union, so a `Session` reads and writes without a `type`
field. The backend now writes `Session`, `SessionSummary` and `Attachment` through the generated types; their fields
it leaves empty were null on the wire already. Serde picks the first variant that fits, and every reply fits
`UserMessage`, whose extra fields are optional: a reply reads as a `UserMessage` with role `ASSISTANT` and loses its
answers and recalled Facts. So `role`, not the variant, tells them apart, and the terminal client still reads
`Session` and `Message` through its own types. An absent optional field still goes out as null; the backend reads
null as left out in a batch and a harness save, so the terminal client sends the generated `SendMessages`. The
`wirespec_wire` tests pin both, and `wirespec_roundtrip` pins every type against the captured wire.

## Amendment: `AssistantMessage` comes first in `Message` (2026-12-03)

The contract now declares `type Message = AssistantMessage | UserMessage`. A user Message lacks the fields a reply
requires, so serde reads each Message as its own variant, and the terminal client reads `Message` through the
generated type. Its `Session` stays hand-written, as it also reads a `SessionSummary`.

## Amendment: the routes and the terminal client go through the generated endpoints (2026-12-21)

Since Wirespec 0.24.3 the generated endpoint functions (`to_raw_request`, `from_raw_request`, `to_raw_response`,
`from_raw_response`) encode path segments, leave an absent query parameter out, read and write headers of a refined
type and keep the body of a status the contract does not declare. Both Rust sides now go through them, with one
`Serialization`, `pa_contract::Wire`:

- Every backend route but the ReplyStream reads its request as the endpoint's generated `Request` and answers its
  generated `Response` (`crates/adapters/src/inbound/http/wire.rs`). The contract declares every status the backend
  answers; a Problem at a status it does not declare is still answered, and logged as an error.
- The terminal client builds each request with `to_raw_request` and reads the answer with `from_raw_response`. It no
  longer writes a wire type of its own.
- A Bytes body declares its `Content-Type` as a header, as the content type is up to the transport: Wirespec
  describes the shape and the status. `Wire` passes a Bytes body through as it is and reads every other body as JSON.
- The web client uploads attachments and speech with the generated client.

The generated `Handler` and `Call` traits are not used, as their futures are not Send, and the ReplyStream stays a
hand-written WebSocket, as a channel has no path. `docs/research/wirespec-rust-mismatches-2026-11.md` lists what stays
hand-written and why.

## Amendment: Message union discriminated by singleton role enums; bounded integer types (2026-12-21)

Two upstream issues handled in the contract:

- **Issue 1 (untagged union):** `UserMessage` now carries `role: UserRole` (`enum UserRole { USER }`) and
  `AssistantMessage` carries `role: AssistantRole` (`enum AssistantRole { ASSISTANT }`). A reply payload cannot
  deserialize as `UserMessage` because `"ASSISTANT"` is not a valid `UserRole`; serde falls through to
  `AssistantMessage`. Variant order no longer matters.
- **Issue 3 (Integer always i64):** `Position.position` is `Ordinal = Integer(0, _)` and
  `SyncSettings.intervalMinutes` is `SyncInterval = Integer(1, 1440)`. The backend calls the generated `validate()`
  instead of `usize::try_from` / `u32::try_from`, keeping the same Problem responses.

## Amendment: the shared types and the serialization traits come from `wirespec-serde` (2026-12-23)

Wirespec 0.26.0 publishes the `wirespec-serde` crate, which holds the shared types of the generated Rust code and
implements the serialization traits for every `Format`. `pa_contract::Wire` is now such a `Format`, and both Rust sides
let the crate add `application/json` to a message without a `Content-Type`. The wire is the same as before.

`Wire` is not the crate's own `Json`, because that writes an absent `T?` as null, writes a Bytes body as a base64
string, and reports an unreadable value as one text with the path and the reason. The Wirespec that generates the Rust
and the crate in `Cargo.toml` have to be the same version. Since 0.26.0 the futures of the generated `Handler` and `Call`
traits are Send; the routes and the terminal client do not use them yet.

## Amendment: the generated code is not checked in (2026-12-24)

Both sides generate their types from `contract/session.ws` when they are built, so a checkout cannot hold output that
is behind the contract:

- `crates/contract/build.rs` writes the Rust to Cargo's `OUT_DIR`, on the first build and after a change to the
  contract. It replaces `make generate-rust`.
- `client/scripts/generate.mjs` writes the TypeScript to `client/src/generated`, which Git ignores. `npm ci` and the npm
  commands that read it run it first; it does nothing while the output is up to date.

The cost: building the backend needs Node, and the first build needs the network to fetch the Wirespec compiler.

## Amendment: only the contract, the handlers and what the Wirespec packages lack (2026-12-24)

What Wirespec generates or ships in its packages is no longer written here:

- **Backend.** An endpoint is one line in `http::routes` and a handler from the generated `Request` to the generated
  `Response`. The method, the path and the reading and writing come from the generated code, through the `endpoints!`
  macro in `crates/adapters/src/inbound/http/wire.rs`. A handler answers a Problem as an error, which the `Problems`
  layer writes. Only the ReplyStream's route still names its path, as a channel has none.
- **Terminal client.** It calls the generated `Client`; `Http` is its `Transportation`.
- **Web client.** It sends with `@flock/wirespec/fetch`, which percent-encodes the path segments, and reads and writes
  with `@flock/wirespec/serialization`. A JSON body now has the `Content-Type` `application/json`.
- **Tests of Wirespec itself** are gone: that its Rust and TypeScript agree, and how its endpoint code reads and writes.

The wire changes in two ways no client notices. The members of a JSON object come in alphabetical order. An answer to an
Approval with both a malformed id and an unreadable body is 400, where it was 404.

What stays, and what Wirespec would need for it to go:

- `pa_contract::Wire`: an option to leave an absent `T?` out, and the path of an unreadable value apart from the reason.
- `crates/contract/build.rs`: a crate that runs the compiler from a build script.
- `client/scripts/generate.mjs`: a compiler that leaves files that did not change alone and removes the ones it no longer
  writes.
- The Bytes case of the web client's serialization: raw bytes for a Bytes body.
- `wire.rs` and `Http`: conversions between its raw messages and the types of the `http` crate, and a `Handler` that can
  fail.
