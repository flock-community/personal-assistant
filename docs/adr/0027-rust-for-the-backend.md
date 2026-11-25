# The backend is written in Rust

Supersedes ADR 0004.

## Context

- ADR 0004 chose Kotlin on the JVM for the backend. It rejected Rust because each turn waits for the model, so faster
  backend code does not change what the user sees. That reason still holds.
- ADR 0004 opens the decision again if the Gradle edit-and-test loop is too slow. The loop of the Kotlin backend was a
  Gradle daemon, a Spring context per test class and a JVM start for each run of the app.
- The backend runs on the user's own machine, next to the model server. Memory and start time count there: the laptop
  sleeps and wakes (ADR 0011), and the model server needs most of the memory.
- The terminal client (ADR 0026) is already Rust.
- The work does not need an agent framework (ADR 0004). It needs an HTTP server, SQLite with sqlite-vec, a streaming
  OpenAI-compatible client, an ICS parser and an MCP client over stdio. Rust has a library for each.
- A Rust port of the backend now exists in the Cargo workspace at the repository root. It serves the same contract,
  runs the same migrations, passes the ported tests of the Kotlin backend and the client's end-to-end tests against a
  real backend, and has the Gmail Connector and the evaluation harness.

## Decision

We write the backend in Rust. It is the Cargo workspace at the repository root, with its crates in `crates/`: a
domain crate without IO, an application crate that owns the ports, an adapter crate, a server-rendered web crate, the
`personal-assistant` binary, the `connector-gmail` program and the evaluation harness. We remove the Kotlin backend in `server/`.

## Why

- One binary with SQLite and sqlite-vec compiled in. There is no JVM to install, no extension file to download and no
  Gradle build to run before the app starts.
- The app starts without a JVM warm-up and keeps no JVM heap next to the model server. The memory stays with the
  model.
- The test loop is `cargo test`. A test builds the services over in-memory fakes without a framework context.
- The type system makes the ports and the egress rule of ADR 0002 and ADR 0020 explicit. The egress test reads the
  sources and fails the build when a module other than the model gateway, the calendar adapter and the Connector's
  HTTP module could open a connection.
- The backend, the Connector and the terminal client use one language and one toolchain.

## Considered options

- **Keep Kotlin.** Rejected. It works, but it costs a JVM next to the model server, a slow edit-and-test loop and a
  second toolchain beside the terminal client.
- **TypeScript.** Rejected. It shares a language with the PWA client, but it needs a Node runtime on the machine and
  gives no gain in start time or memory over Rust for this work.

## Consequences

- The wire contract is `contract/session.ws`. The PWA client generates its types from it. The backend and the
  terminal client write the types out by hand, because Wirespec has no Rust emitter.
- The store applies the versioned migrations of ADR 0016 itself and adopts the Flyway history of a database that the
  Kotlin backend wrote. Existing databases open as they are.
- The Gmail Connector of ADR 0022 is a Rust program in the same workspace, and so is the terminal client of
  ADR 0026 (`crates/tui`). One `Cargo.lock` and one `target/` serve them all.
- Configuration is `config.toml` and `PA_*` environment variables in place of `application.yml`. Secrets come from the
  environment only, as before.
- CI runs `make check`: `cargo fmt --check`, clippy with warnings denied, and the tests.
- The Rust toolchain must be 1.99 or newer.
- We open this decision again if a library the backend needs has no maintained Rust crate.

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
