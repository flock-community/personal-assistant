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

## Amendment: a role of one value discriminates `Message` (2026-11-25)

Wirespec leaves the untagged union as it is, so the contract discriminates `Message` itself: `UserMessage.role` is a
`UserRole` and `AssistantMessage.role` an `AssistantRole`, each an enum of one value, in place of the shared `Role`.
The wire is unchanged. A reply no longer reads as a `UserMessage`, because `ASSISTANT` is not a `UserRole`, so serde
moves on to `AssistantMessage`: the generated `Message` reads every captured `Session` as it came, and the variant,
not only `role`, tells them apart. TypeScript gets `role` as a literal type, and narrows a `Message` on it.
