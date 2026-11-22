# Wirespec 0.23.12 Rust emitter against the real wire (2026-11)

What the Rust types Wirespec 0.23.12 generates (`-l Rust -e RustSerde --shared`) make of the JSON this system really
sends. Each section below is one upstream issue, written so it can be filed as it is.

## Method

- The `http_api` test harness writes every exchange to a file when `PA_WIRE_CAPTURE` is set. One run of the suite
  (95 tests) gave 441 exchanges, covering 84 of the 86 endpoints and most of their statuses; the other two, the
  attachment upload and download, are covered by a live test. The distinct shapes, up
  to 4 per endpoint and status, are in `crates/adapters/tests/fixtures/wire/samples.json` (227 response bodies, 42
  request bodies). To refresh them: `PA_WIRE_CAPTURE=<file> cargo test -p pa-adapters --test http_api`, then keep the
  distinct shapes per endpoint and status.
- `crates/adapters/tests/wirespec_roundtrip.rs` reads each sample into its generated type, writes it back with serde
  and compares the two JSON values (numbers compared as numbers). The two sweep tests pin the difference per type. Live
  tests add what the suite does not capture: an upload (`Attachment`), the Message it is attached to, and the
  `ReplyEvent`s of the reply stream. One test per issue below is the minimal repro.
- `crates/contract/tests/typescript_agrees.rs` reads both generated trees statically and compares all 120 models:
  fields, optionality, enum values, refined patterns and union variants. They agree. The differences between the two
  emitters are in how they write and read the wire, not in the types (see issue 2).
- The generated `endpoint/`, `client/` and `channel/` code was read against the routes in
  `crates/adapters/src/inbound/http.rs`. Paths and methods match the backend for all 86 endpoints.

Request samples are what the tests send, written as the TypeScript client writes them: an absent optional field is
left out.

## Upstream issues

### 1. An untagged union reads every value as its first variant that fits

Affected: `Message` (in `Session`, from `GetSession`, `OpenSession`, `CloseSession`, `RemoveSessionMail`,
`DiscussMail`).

Contract:

```
type UserMessage { role: Role, messageId: MessageId, authoredAt: Instant, text: String, mode: String?, attachments: Attachment[]? }
type AssistantMessage { role: Role, messageId: MessageId, authoredAt: Instant, text: String, answers: MessageId[], recalled: RecalledFact[] }
type Message = UserMessage | AssistantMessage
```

Expected: a reply reads as `Message::AssistantMessage` and writes back as it came:

```json
{"role":"ASSISTANT","messageId":"00000000-0000-4000-8000-000000000001","authoredAt":"2026-09-24T08:00:00Z","text":"ok","answers":["00000000-0000-4000-8000-000000000000"],"recalled":[]}
```

Generated Rust:

```rust
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Message {
    UserMessage(UserMessage),
    AssistantMessage(AssistantMessage),
}
```

Actual: serde tries `UserMessage` first. Its only fields beyond the shared ones are optional, and serde ignores
unknown fields, so every reply reads as `Message::UserMessage` with role `ASSISTANT`. Writing it back drops `answers`
and `recalled` and adds `"mode": null, "attachments": null`.

Suggested fix: when a type is a variant of an untagged union, emit `#[serde(deny_unknown_fields)]` on it, so a value
with fields of another variant falls through to the next one. Alternatively order the variants so the one with the
most required fields is tried first, or let the contract name a discriminator field and emit `#[serde(tag = "...")]`.

Test: `issue_1_the_untagged_union_reads_an_assistant_message_as_the_user_message_variant`; the `Session` row of
`every_captured_response_reads_and_writes_back_as_the_backend_sent_it_but_for_the_pinned_issues`.

### 2. An absent optional field is written as null, not left out

Affected: every optional field of every model, on write. Seen in the samples of `ApprovalAnswer`, `HarnessSettings`
(31 fields), `ModeCatalog`, `SendMessages`, `SyncSettings`, `TaskChange`, `TaskDraft`, `TranscriptionView` (its
`install`) and `ReplyEvent`.

Contract:

```
type DraftRevisionRequest { current: String?, instruction: String? }
```

Expected: `{"current":"draft me"}` reads and writes back as `{"current":"draft me"}`.

Generated Rust:

```rust
pub struct DraftRevisionRequest {
    #[serde(rename = "current")]
    pub current: Option<String>,
    #[serde(rename = "instruction")]
    pub instruction: Option<String>,
}
```

Actual: it writes `{"current":"draft me","instruction":null}`. Reading is fine: a missing field reads as `None`.

The two emitters disagree on this. The TypeScript emitter types the field as `string | undefined`, so
`JSON.stringify` leaves it out and a reader's type does not allow the `null` the Rust side writes. A backend that
treats null as a value, as a partial settings update does, takes a Rust request as "clear this field" where the
TypeScript one meant "leave it".

Suggested fix: emit `#[serde(default, skip_serializing_if = "Option::is_none")]` on every `Option` field, so both
emitters put the same JSON on the wire. If null must stay possible, make it an emitter option.

Tests: `issue_2_an_absent_optional_field_is_written_as_null_not_left_out`; the request sweep
`every_captured_request_reads_into_the_generated_type_and_writes_back_with_null_for_what_it_left_out`;
`a_reply_event_writes_back_null_for_the_approval_failure_and_shortfall_the_backend_leaves_out`.

### 3. Integer is always a signed i64

Affected: every `Integer` field, such as `Attachment.size`, `SpeechModelView.bytes`, `SpeechInstall.doneBytes`, the
counts of `ErasedEverything`, `Position.position`.

Contract:

```
type Attachment { attachmentId: AttachmentId, name: String, mediaType: String, size: Integer, kind: AttachmentKind }
```

Expected: a size can be written from the `u64` (or `usize`) a Rust program holds it in, and a negative size does not
read.

Generated Rust:

```rust
#[serde(rename = "size")]
pub size: i64,
```

Actual: the backend writes `size: a.size as i64`, and `{"size": -1}` reads. A size over `i64::MAX` does not read at all.

Suggested fix: honour a lower bound on the type (`Integer(0, _)`, or a refined Integer) and emit `u64` for it, or
offer an emitter option for unsigned integers. `Integer32` already maps to `i32`; an unsigned counterpart would do.

Test: `issue_3_integer_is_a_signed_i64_so_a_negative_size_reads`.

### 4. A refined type does not check its pattern when it is read

Affected: `MessageId`, `AttachmentId`, and every other refined String with a pattern.

Contract:

```
type MessageId = String(/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/g)
```

Expected: `"not-a-uuid"` does not read as a `MessageId`, or the reader is told it is invalid.

Generated Rust:

```rust
#[serde(transparent)]
pub struct MessageId { pub value: String }
impl MessageId {
    pub fn validate(&self) -> bool {
        return regex::Regex::new(r"^[0-9a-f]{8}-...$").unwrap().is_match(&self.value);
    }
}
```

Actual: any string reads. The pattern is only checked when the caller remembers `validate()`, and each call compiles
the expression again.

Suggested fix: emit `#[serde(try_from = "String")]` with a `TryFrom<String>` that checks the pattern, or keep
`transparent` and document that `validate()` must be called. Either way, compile the expression once
(`std::sync::LazyLock<Regex>`).

Test: `issue_4_a_refined_type_reads_a_value_its_pattern_refuses`.

### 5. An enum value the reader does not know fails the whole body

Affected: every enum, such as `RoundOutcome`, `ReplyEventKind`, `ApprovalStatus`.

Contract:

```
enum RoundOutcome { BRIEFED, NOTHING, UNCHANGED, YIELDED, EXPIRED, FAILED }
```

Expected: a client built against an older contract can still read a `RoundStatus` whose `last.outcome` is a value
added later, and tell that one field is unknown.

Generated Rust: a hand-written `Deserialize` that calls `from_label` and fails with `Unknown RoundOutcome: SNOOZED`.

Actual: the whole body fails to read.

Suggested fix: an emitter option to add a catch-all variant, such as `Unknown(String)`, to every enum. Strict reading
can stay the default.

Test: `issue_5_an_enum_value_the_reader_does_not_know_refuses_the_whole_body`.

### 6. A status the contract does not declare loses its body

Affected: every endpoint's `from_raw_response`.

Expected: a client that gets a status the contract does not list (a 403 from a proxy, a 500, a 413 from a body limit)
can still read the status and the body.

Generated Rust:

```rust
_ => { return Err(WirespecError::UnexpectedStatus(response.status_code)); }
```

Actual: the body is dropped. With a backend that answers a Problem for every error, the caller loses the code and
description.

Suggested fix: emit a catch-all response variant, such as `ResponseDefault { status: i32, body: Option<Vec<u8>> }`,
or return the `RawResponse` inside the error.

Test: none in code; read from `crates/contract/src/generated/endpoint/*.rs`. On our side the contract now declares
every status the backend answers (see below), so this only bites for 403 and 500.

### 7. Header and query parameters cannot be written or read for refined and enum types

Affected: `PostVoiceNote` (headers `Voice-Note-Id: MessageId`, `Voice-Note-Authored-At: Instant`), and any header or
query parameter whose type is not `String`.

Generated Rust:

```rust
pub trait ParamSerializer { fn serialize_param<T: 'static>(&self, value: &T, r#type: TypeId) -> Vec<String>; }
pub trait ParamDeserializer { fn deserialize_param<T: 'static>(&self, values: &[String], r#type: TypeId) -> Result<T, WirespecError>; }
```

Actual: with only `T: 'static`, an implementation cannot format or parse `T`. It has to downcast through `Any` for
each concrete type of the contract, by hand. `PathSerializer` and `PathDeserializer` take `T: Display` and
`T: FromStr`, and every refined type and enum already implements both.

Suggested fix: bound `serialize_param` by `T: Display` and `deserialize_param` by `T: FromStr`, as for paths. For
arrays, emit the split and join in the endpoint code.

Test: none in code; read from `crates/contract/src/generated/wirespec.rs` and `endpoint/post_voice_note.rs`.

### 8. The async traits return futures that are not Send

Affected: every `Handler`, every `Call`, and `Transportation`.

Generated Rust:

```rust
pub trait Handler { async fn get_mail(&self, request: Request) -> Response; }
pub trait Transportation { async fn transport(&self, request: &RawRequest) -> Result<RawResponse, WirespecError>; }
```

Actual: `async fn` in a public trait gives a future with no `Send` bound. A caller cannot `tokio::spawn` it or serve
it from a multi-threaded router (axum, topcoat), and rustc warns about it (`async_fn_in_trait`).

Suggested fix: emit `fn get_mail(&self, request: Request) -> impl Future<Output = Response> + Send;`, or annotate the
traits with `trait_variant::make(Send)`.

Test: none in code; read from the generated `endpoint/` and `wirespec.rs`.

### 9. A channel has no path, and its listener is not Send

Affected: `channel ReplyStream -> ReplyEvent`.

Generated Rust:

```rust
pub trait Listener { fn reply_stream(&self, handler: Box<dyn Fn(ReplyEvent) -> ()>); }
```

Actual: the contract cannot say where the channel is (`/sessions/{id}/stream`), so neither side can be generated from
it, and the handler cannot move to another thread. Both sides of our WebSocket stay hand-written.

Suggested fix: let a channel declare a path with parameters, and emit `Box<dyn Fn(ReplyEvent) + Send + Sync>`.

### 10. The generated code does not compile clean without allows

Affected: every generated file.

Actual: each file has `use regex;` whether it uses it or not, endpoint modules are `pub mod GetMail`, and the generated
`mod.rs` starts with `#![allow(warnings)]`. A crate with `clippy -D warnings` needs
`#[rustfmt::skip] #[allow(clippy::all, non_snake_case)]` on the module (`crates/contract/src/lib.rs`).

Suggested fix: import `regex` only where a pattern is used, and use snake case module names (or emit
`#[allow(non_snake_case)]` on them).

## Issues on our side

Fixed in this branch:

- The backend refused `"attachments": null` in a batch and every null in a harness save, which is what the generated
  types send for an absent field. Both now read null as left out (`fix: the backend reads null for an absent optional
  field of a batch or a harness save`). The `wirespec_wire` tests that pinned the refusals now pin that it works.
- A body a route could not read answered a plain-text 400, and one over the body limit a plain-text 413; the contract
  promises a Problem. A layer now answers both as a Problem (`invalid-fields`, `too-large`) (`fix: a body a route
  cannot read answers a Problem, not plain text`).
- The contract left out statuses the backend answers: 424 on `ListMailLabels`, `ListMail` and `GetMail`; 413 on
  `PostVoiceNote` and `PostTranscription`; 400 on the 11 endpoints that read a JSON body without declaring it; the
  `Range` request header and 206 and 416 on `GetAttachment` (`fix: the contract declares every status the backend
  answers`). The TypeScript transport now reads those Problems (`mail-unavailable` was `unexpected-response` before).
- The terminal client sends the generated `SendMessages` (`refactor: the terminal client sends the generated
  SendMessages`).

Left as they are:

- `TaskDraft`, `TaskChange`, `ProjectDraft` and `ModeDefinition` require `description` in the contract; the backend
  reads a missing one as empty. Every client sends it, so only a hand-written request notices.
- `TranscriptionView.install` and `ReplyEvent` leave an absent field out, where every other view sends null. Both are
  valid against the contract and both clients read either. They only show up in the sweep through issue 2.
- The `GetAttachment` response headers (`Content-Type`, `Content-Disposition`, `Content-Range`) and the 403 that
  `TrustedOrigins` answers on every route are not in the contract.
- The backend's request DTOs that were never blocked by the emitter (names, tokens, positions, done and archived
  flags) stay hand-written. Moving them to the generated types is a separate refactor.

## What blocks the generated endpoints and clients

Nothing here adopts them. To serve or call through `endpoint/` and `client/`, we would need:

- Issue 8: `Send` futures, for the topcoat router and `tokio::spawn`.
- Issue 7: header parameters of refined types, for `PostVoiceNote`.
- Issue 6: a catch-all response, for the 403 and 500 that are not in the contract.
- Issue 9: a channel with a path, for `/sessions/{id}/stream`.
- Bytes bodies: `serialize_body` gets a `Vec<u8>` by `TypeId`, so the serializer has to special-case it, and the
  `Content-Type` an upload declares is not in `RawRequest`. `GetAttachment` answers headers that the contract cannot
  carry. These two endpoints stay hand-written either way.
- Path segments are not percent-encoded by the generated code; the `Transportation` has to encode them (the TypeScript
  client has the same gap, which is why `http-transport.ts` calls `encodeURIComponent` on mail ids).
- An absent optional query parameter is put in `RawRequest.queries` as a key with an empty list, so the transport has
  to drop it.
- Issues 1 and 2 for the bodies themselves.
