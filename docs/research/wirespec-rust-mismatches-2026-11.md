# Wirespec 0.23.12 Rust emitter: report of all issues (2026-11)

Filed upstream as https://github.com/flock-community/wirespec/issues/803 (one issue holding sections 1 to 13). Each numbered section is written to stand alone as an issue body. The "Our references" line
at the end of each section points into this repository and is not part of the issue body.

## Summary

Wirespec version: 0.23.12, Rust emitter with serde (`compile -l Rust -e RustSerde --shared`). The TypeScript emitter of
the same version was used for comparison. 0.24.0, which this repository uses since, generates the same Rust and
TypeScript for this contract, so every issue below stands upstream. 0.24.3, which this repository uses since
2026-12, fixes issues 6, 7, 12 and 13 in the Rust emitter; their tests now pin the fix. Issues 1 and 3 are
handled in the contract as of 2026-12-21. The other issues stand.

Rust is generated with 0.26.0 since 2026-12-23, with the shared types and the serialization traits from its
`wirespec-serde` crate (ADR 0026). That fixes issue 8: the futures are Send. Issues 2 and 11 stand: the crate writes an
absent field as null, and a Bytes body as base64 unless its content type is `application/octet-stream`.
`pa_contract::Wire` still handles both.

Both sides generate with 0.26.1 since 2026-12-24. Its TypeScript passes the strict tsconfig of the client, so the script
that patched the output is gone.

`crates/contract/tests/wirespec_endpoints.rs`, which the sections below refer to, was removed on 2026-12-24: it tested
Wirespec, not this repository. The web client now sends with Wirespec's own fetch, which encodes the path segments (issue
12). ADR 0026, amendment of that date, lists what is still written by hand and what Wirespec would need for it to go.

How we tested: we captured the real HTTP traffic of a backend whose wire the contract describes, 441 request and
response exchanges from its test suite, covering 84 of its 86 endpoints (the other two, a bytes upload and download,
by a separate live test). We kept the distinct JSON shapes per endpoint and status (227 response bodies, 42 request
bodies), read each into the type the Rust emitter generates, wrote it back with serde, and compared the two JSON values
(numbers compared as numbers). We compared the generated Rust and TypeScript models statically (120 models: field
names, optionality, enum values, refined patterns, union variants; they agree), and read the generated endpoint,
client and channel code against the backend's routes. Each issue below has a minimal reproducing test. In this
repository, `make wire-samples` captures the wire again and rewrites the samples.

| # | Issue | Severity | Blocks |
|---|-------|----------|--------|
| 1 | An untagged union reads every value as its first variant that fits | High | Types |
| 2 | An absent optional field is written as null, not left out | High | Types |
| 3 | Integer is always a signed i64 | Low | Types |
| 4 | A refined type does not check its pattern when it is read | Medium | Types |
| 5 | An enum value the reader does not know fails the whole body | Low | Types |
| 6 | A status the contract does not declare loses its body | Medium | Endpoints and clients |
| 7 | Header and query parameters cannot be written or read for refined and enum types | High | Endpoints and clients |
| 8 | The async traits return futures that are not Send | High | Endpoints and clients |
| 9 | A channel has no path, and its listener is not Send | Medium | Channels |
| 10 | The generated code does not compile clean without allows | Low | All generated code |
| 11 | A bytes body has no Content-Type and shares the JSON body serializer | Medium | Endpoints and clients |
| 12 | Path segments are not percent-encoded | Medium | Endpoints and clients |
| 13 | An absent optional query parameter is sent as a key with an empty list | Low | Endpoints and clients |

Severity: High means data is lost or a common use does not work; Medium means it works with a workaround in hand
written code; Low means an inconvenience or a stricter behaviour than wanted.

## 1. An untagged union reads every value as its first variant that fits

Affected: every union whose first variant has only optional fields beyond those it shares with a later variant.

Contract:

```
enum Role { USER, ASSISTANT }
type UserMessage { role: Role, text: String, mode: String? }
type AssistantMessage { role: Role, text: String, answers: String[] }
type Message = UserMessage | AssistantMessage
```

Expected: `{"role":"ASSISTANT","text":"ok","answers":["m1"]}` reads as `Message::AssistantMessage` and writes back as
it came.

Generated Rust:

```rust
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum Message {
    UserMessage(UserMessage),
    AssistantMessage(AssistantMessage),
}
```

Actual: serde tries `UserMessage` first. Its only extra field is optional and serde ignores unknown fields, so every
`AssistantMessage` reads as `Message::UserMessage`. Writing it back drops `answers` and adds `"mode": null`.

Suggested emitter fix: emit `#[serde(deny_unknown_fields)]` on a type when it is a variant of an untagged union, so a
value with another variant's fields falls through to the next variant. Alternatives: try the variant with the most
required fields first, or let the contract name a discriminator field and emit `#[serde(tag = "...")]`.

Reproducing test: read the JSON above into `Message` and match on the variant; it is `UserMessage`.

Our references: `issue_1_the_union_reads_each_message_as_its_own_variant_with_the_reply_first` and the `Session` row
of the response sweep, both in `crates/adapters/tests/wirespec_roundtrip.rs`, and
`a_session_reads_its_reply_through_the_generated_message_union` in `crates/adapters/tests/http_api.rs`.

Our stance: upstream (wirespec#803) keeps the untagged default, so we resolved it in the contract (2026-12-21) by
giving each variant a singleton role enum. `UserMessage` has `role: UserRole` (`enum UserRole { USER }`) and
`AssistantMessage` has `role: AssistantRole` (`enum AssistantRole { ASSISTANT }`). A payload with `"role":"ASSISTANT"`
fails to deserialize as `UserMessage` because only `"USER"` is a valid `UserRole`, so serde falls through to
`AssistantMessage`. Order no longer matters; `a_reply_does_not_fit_user_message_because_role_is_discriminated` in
`crates/contract/tests/message_union.rs` pins this. Rust code, the terminal client included, reads through the
generated `Message`.

## 2. An absent optional field is written as null, not left out

Affected: every optional field of every model, when written.

Contract:

```
type DraftRequest { current: String?, instruction: String? }
```

Expected: `{"current":"draft me"}` reads and writes back as `{"current":"draft me"}`.

Generated Rust:

```rust
pub struct DraftRequest {
    #[serde(rename = "current")]
    pub current: Option<String>,
    #[serde(rename = "instruction")]
    pub instruction: Option<String>,
}
```

Actual: it writes `{"current":"draft me","instruction":null}`. Reading is fine: a missing field reads as `None`.

The Rust and TypeScript emitters disagree here. TypeScript types the field as `string | undefined`, so
`JSON.stringify` leaves it out, and a TypeScript reader's type does not allow the `null` the Rust side writes. A server
that treats null as a value, as a partial update does, takes a Rust request as "clear this field" where the same
request from TypeScript means "leave it".

Suggested emitter fix: emit `#[serde(default, skip_serializing_if = "Option::is_none")]` on every `Option` field, so
both emitters put the same JSON on the wire. If writing null must stay possible, make it an emitter option.

Reproducing test: read `{"current":"draft me"}` into `DraftRequest` and write it back.

Our references: `issue_2_an_absent_optional_field_is_written_as_null_not_left_out` in
`crates/adapters/tests/wirespec_roundtrip.rs`; its sweeps write back through `Wire` and pin that no null is left.
Handled here since 2026-12-21: `pa_contract::Wire` leaves every null
member out of what it writes, at every depth, and keeps array items and the order of the members, so both Rust sides
put the bytes on the wire that the TypeScript client does. The contract has no `T?` as an item of an array or a value
of a dict, so a null member is always an absent `T?`. With that, wirespec PR #812 (`skip_serializing_if` on every
`Option`) is not needed here and can be closed.

## 3. Integer is always a signed i64

Affected: every `Integer` field, including sizes and counts that cannot be negative.

Contract:

```
type Upload { name: String, size: Integer }
```

Expected: a size can be written from the `u64` or `usize` a Rust program holds it in, and a negative size does not
read.

Generated Rust:

```rust
#[serde(rename = "size")]
pub size: i64,
```

Actual: the writer casts (`size as i64`), `{"size": -1}` reads, and a size over `i64::MAX` does not read at all.

Suggested emitter fix: honour a lower bound (`Integer(0, _)` or a refined Integer) and emit `u64` for it, or offer an
emitter option for unsigned integers.

Reproducing test: read `{"name":"a","size":-1}` into `Upload`; it reads with `size == -1`.

Our references: `issue_3_integer_is_a_signed_i64_so_a_negative_size_reads` in
`crates/adapters/tests/wirespec_roundtrip.rs`. Handled in the contract (2026-12-21): `Position.position` is declared
as `Ordinal = Integer(0, _)` and `SyncSettings.intervalMinutes` as `SyncInterval = Integer(1, 1440)`. The backend
calls the generated `validate()` on each and rejects an out-of-range value with the same Problem as before.

## 4. A refined type does not check its pattern when it is read

Affected: every refined `String` with a pattern.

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

Actual: any string reads. The pattern is checked only when the caller remembers to call `validate()`, and each call
compiles the expression again.

Suggested emitter fix: emit `#[serde(try_from = "String")]` with a `TryFrom<String>` that checks the pattern, or keep
`transparent` and document that `validate()` must be called. In both cases compile the expression once, for example
in a `std::sync::LazyLock<Regex>`.

Reproducing test: read `"not-a-uuid"` into `MessageId`; it reads, and `validate()` is false.

Our references: `issue_4_a_refined_type_reads_a_value_its_pattern_refuses` in
`crates/adapters/tests/wirespec_roundtrip.rs`. Handled here: the backend calls the generated `validate()` of every
refined id it reads before it uses it, the `messageId` and `attachmentId` of a batch, the attachment id of the path
and the `Voice-Note-Id` header, with the Problems it answered before. It keeps no copy of the pattern.

## 5. An enum value the reader does not know fails the whole body

Affected: every enum.

Contract:

```
enum Outcome { DONE, SKIPPED }
type Run { id: String, outcome: Outcome }
```

Expected: a client built against an older contract can still read a `Run` whose `outcome` is a value added later, and
can tell that this one field is unknown.

Generated Rust: a hand-written `Deserialize` that calls `from_label` and fails with `Unknown Outcome: SNOOZED`.

Actual: the whole body fails to read.

Suggested emitter fix: an emitter option that adds a catch-all variant, such as `Unknown(String)`, to every enum.
Strict reading can stay the default.

Reproducing test: read `{"id":"r","outcome":"SNOOZED"}` into `Run`; it fails.

Our references: `issue_5_an_enum_value_the_reader_does_not_know_refuses_the_whole_body` in
`crates/adapters/tests/wirespec_roundtrip.rs`.

## 6. A status the contract does not declare loses its body

Affected: the `from_raw_response` of every endpoint, and so every generated client.

Contract:

```
type Problem { code: String, description: String? }
endpoint GetNote GET /notes/{id: String} -> {
  200 -> Note
  404 -> Problem
}
```

Expected: a client that gets a status the contract does not list (a 403 from a proxy, a 500, a 413 from a body limit)
can still read the status and the body.

Generated Rust:

```rust
_ => { return Err(WirespecError::UnexpectedStatus(response.status_code)); }
```

Actual: the body is dropped. When the server answers every error with a `Problem`, the caller loses its code and
description.

Suggested emitter fix: emit a catch-all response variant, such as `ResponseDefault { status: i32, body:
Option<Vec<u8>> }`, or keep the `RawResponse` inside the error.

Reproducing test: pass a `RawResponse` with status 403 and a JSON body to `GetNote::from_raw_response`; the result is
`Err(UnexpectedStatus(403))`.

Our references: `issue_6_a_status_the_contract_does_not_declare_keeps_its_body` in
`crates/contract/tests/wirespec_endpoints.rs`.

## 7. Header and query parameters cannot be written or read for refined and enum types

Affected: every header or query parameter whose type is not `String`.

Contract:

```
type MessageId = String(/^[0-9a-f-]{36}$/g)
endpoint PostNote POST Bytes /notes # {`Note-Id`: MessageId} -> {
  200 -> Note
}
```

Expected: a `Serializer` can write and read a `MessageId` header the way it writes and reads a path parameter.

Generated Rust:

```rust
pub trait ParamSerializer { fn serialize_param<T: 'static>(&self, value: &T, r#type: TypeId) -> Vec<String>; }
pub trait ParamDeserializer { fn deserialize_param<T: 'static>(&self, values: &[String], r#type: TypeId) -> Result<T, WirespecError>; }
```

Actual: with only `T: 'static`, an implementation cannot format or parse `T`. It has to downcast through `Any` for each
concrete type of the contract, by hand. `PathSerializer` and `PathDeserializer` take `T: Display` and `T: FromStr`, and
every generated refined type and enum already implements both.

Suggested emitter fix: bound `serialize_param` by `T: Display` and `deserialize_param` by `T: FromStr`, as for path
parameters. For array parameters, emit the split and join in the endpoint code.

Reproducing test: a serializer that can only downcast to `String` is the most a generic implementation can do; build
the raw request for `PostNote` with it, and the `Note-Id` header has no value.

Our references: `issue_7_a_header_of_a_refined_type_is_written_and_read` in
`crates/contract/tests/wirespec_endpoints.rs`.

## 8. The async traits return futures that are not Send

Affected: every generated `Handler` and `Call` trait, and `Transportation`.

Contract: any endpoint, such as `GetNote` above.

Expected: a server built on a multi-threaded runtime (tokio with axum, for example) can implement `Handler`, and a
caller can `tokio::spawn` a `Call`.

Generated Rust:

```rust
pub trait Handler { async fn get_note(&self, request: Request) -> Response; }
pub trait Transportation { async fn transport(&self, request: &RawRequest) -> Result<RawResponse, WirespecError>; }
```

Actual: `async fn` in a public trait gives a future with no `Send` bound, so it cannot be spawned or served from a
multi-threaded router. rustc warns about this (`async_fn_in_trait`).

Suggested emitter fix: emit `fn get_note(&self, request: Request) -> impl Future<Output = Response> + Send;`, or
annotate the traits with `#[trait_variant::make(Send)]`.

Reproducing test: `tokio::spawn(async move { client.get_note(id).await })` does not compile.

Our references: read from the generated `endpoint/` and `wirespec.rs`; no test, as it is a compile error.

## 9. A channel has no path, and its listener is not Send

Affected: every `channel`.

Contract:

```
type Event { text: String }
channel Stream -> Event
```

Expected: the contract can say where the channel is, such as a WebSocket at `/notes/{id}/stream`, and a listener's
handler can run on another thread.

Generated Rust:

```rust
pub mod Stream {
    pub trait Sender { fn stream(&self, message: Event); }
    pub trait Listener { fn stream(&self, handler: Box<dyn Fn(Event) -> ()>); }
}
```

Actual: without a path, neither side of the socket can be generated from the contract, and the handler cannot be moved
to another thread.

Suggested emitter fix: let a channel declare a path with parameters, and emit
`Box<dyn Fn(Event) + Send + Sync>` for the handler.

Reproducing test: `std::thread::spawn` with a handler passed to `Listener::stream` does not compile.

Our references: read from the generated `channel/`; no test.

## 10. The generated code does not compile clean without allows

Affected: every generated file.

Contract: any.

Expected: the generated module compiles under `#![deny(warnings)]` and `clippy -D warnings` without allows.

Actual: every file has `use regex;` whether it uses it or not, endpoint modules are named in upper camel case
(`pub mod GetNote`), and the generated `mod.rs` starts with `#![allow(warnings)]`. A crate that builds with
`clippy -D warnings` has to wrap the module in `#[rustfmt::skip] #[allow(clippy::all, non_snake_case)]`.

Suggested emitter fix: import `regex` only where a pattern is used, and name modules in snake case or emit
`#[allow(non_snake_case)]` on them.

Reproducing test: remove the allows and build.

Our references: `crates/contract/src/lib.rs`. Kept here: the generated module is wrapped in
`#[allow(clippy::all, non_snake_case)]` and `#[rustfmt::skip]`, so the workspace builds clean with `-D warnings`.

## 11. A bytes body has no Content-Type and shares the JSON body serializer

Affected: every endpoint with a `Bytes` request or response body.

Contract:

```
endpoint UploadFile PUT Bytes /files/{id: String} # {`File-Name`: String} -> {
  200 -> FileInfo
}
```

Expected: the raw request carries the bytes as they are, with a `Content-Type` the caller chooses (the media type of
the file), and a `BodySerializer` written for JSON does not have to know about bytes.

Generated Rust:

```rust
body: Some(serialization.serialize_body(&request.body, std::any::TypeId::of::<Vec<u8>>())),
headers: std::collections::HashMap::from([(String::from("File-Name"), ...)]),
```

Actual: the bytes go through the same `serialize_body` as every JSON body, told apart only by their `TypeId`. A
serializer that writes JSON with serde turns `\x89PNG` into `[137,80,78,71]`. The raw request has no `Content-Type`
header, and the request type has no field for one, so the caller cannot say what the bytes are.

Suggested emitter fix: pass a `Bytes` body through unchanged instead of calling `serialize_body`, and give a request
with a `Bytes` body a content type (a field on the request, or a `Content-Type` header the endpoint sets). The same for
`Bytes` responses on the server side.

Reproducing test: build the raw request for `UploadFile` with a serde_json `BodySerializer`; its body is
`[137,80,78,71]` and its only header is `File-Name`.

Our references: `issue_11_a_bytes_body_goes_through_the_body_serializer_with_the_content_type_its_header_declares` in
`crates/contract/tests/wirespec_endpoints.rs`.

## 12. Path segments are not percent-encoded

Affected: every endpoint with a path parameter, in `to_raw_request`. The TypeScript client has the same gap.

Contract:

```
endpoint GetMail GET /mail/{id: String} -> {
  200 -> Mail
}
```

Expected: a path parameter `a/b c?d` reaches the server as one segment, `a%2Fb%20c%3Fd`.

Generated Rust:

```rust
path: vec![String::from("mail"), serialization.serialize_path(&request.path.id, std::any::TypeId::of::<String>())],
```

Actual: the segment is `a/b c?d` as the serializer wrote it. A transport that joins the segments with `/` sends
`/mail/a/b c?d`: another path, a space, and a query. Each `Transportation` has to encode the segments itself, and the
`RawRequest` does not say whether they are encoded.

Suggested emitter fix: percent-encode each segment in `to_raw_request` and decode it in `from_raw_request`, or document
that `RawRequest.path` holds decoded segments that the transport must encode.

Reproducing test: build the raw request for `GetMail` with id `a/b c?d`; the second segment is `a/b c?d`.

Our references: `issue_12_a_path_segment_is_percent_encoded` in `crates/contract/tests/wirespec_endpoints.rs`.

## 13. An absent optional query parameter is sent as a key with an empty list

Affected: every endpoint with an optional query parameter.

Contract:

```
endpoint GetCalendar GET /calendar ?{from: String?, to: String?} -> {
  200 -> Calendar
}
```

Expected: with both parameters absent, `RawRequest.queries` is empty.

Generated Rust:

```rust
queries: std::collections::HashMap::from([
    (String::from("from"), request.queries.from.as_ref().map(|it| serialization.serialize_param(it, ...)).unwrap_or(Vec::<String>::new())),
    (String::from("to"), ...),
]),
```

Actual: `queries` holds `from` and `to`, each with an empty list. A transport that writes every key sends `?from=&to=`,
which a server reads as two empty values, not as absent. Each transport has to drop the empty keys.

Suggested emitter fix: insert a query key only when the parameter has a value.

Reproducing test: build the raw request for `GetCalendar` with `None, None`; `queries` has two keys with empty lists.

Our references: `issue_13_an_absent_query_parameter_is_left_out` in
`crates/contract/tests/wirespec_endpoints.rs`.

---

## Not for upstream: issues on our side

Fixed in PR #252:

- The backend refused `"attachments": null` in a message batch and every null in a harness save, which is what the
  generated types send for an absent field (issue 2). Both now read null as left out. The `wirespec_wire` tests in
  `crates/adapters/tests/http_api.rs` pin that it works.
- A body a route could not read answered a plain-text 400, and one over the body limit a plain-text 413, where the
  contract promises a Problem. A layer now answers both as a Problem (`invalid-fields`, `too-large`).
- The contract left out statuses the backend answers: 424 on `ListMailLabels`, `ListMail` and `GetMail`; 413 on
  `PostVoiceNote` and `PostTranscription`; 400 on the 11 endpoints that read a JSON body without declaring it; the
  `Range` request header with 206 and 416 on `GetAttachment`. The TypeScript transport now reads those Problems.
- The terminal client sends the generated `SendMessages`.

## Not for upstream: left on purpose

Since 0.24.3, issues 6, 7, 12 and 13 are fixed in the Rust emitter, and the backend and the terminal client go through
the generated endpoint functions (ADR 0026, amendment of 2026-12-21). The TypeScript emitter is unchanged: it still
does not percent-encode a path segment (issue 12), so the web client encodes each one itself.

- Every route reads the generated `Request` of its endpoint and answers its generated `Response`, through
  `crates/adapters/src/inbound/http/wire.rs`. The ReplyStream's handshake is the endpoint `OpenReplyStream` next to
  the channel (issue 9): its route answers 404 through it when the Session does not exist, and upgrades otherwise. The contract now declares the 409 of SummarizeMail, CheckMail
  and ReviseMailDraft and the 400 of CloseMailRunRow, SwitchFeature and RemoveFeatureSecret, which the backend
  answered. A Problem at a status the contract does not declare is still answered, and logged as an error.
- The Bytes endpoints declare `Content-Type` as a header: the request header of UploadAttachment, PostVoiceNote and
  PostTranscription, and the response header of GetAttachment and GetFeatureMedia, with `Content-Disposition` and
  `Content-Range` on GetAttachment. The content type is up to the transport, so it is a header, not part of the body
  type. The security and caching headers of those responses are the transport's and are not in the contract.
- The 403 that `TrustedOrigins` answers on every route, to a request from a page of another origin, is transport-level
  and is not declared per endpoint; the header comment of `contract/session.ws` says so. Since 0.24.3 a generated
  client keeps the body of a status its endpoint does not declare (issue 6), so it still reads that Problem.
- `pa_contract::Wire` is the one Serialization of both Rust sides. It tells a Bytes body from JSON by its TypeId
  (issue 11) and answers a JSON body that is not its type with the path of the value, which the backend answers as
  an invalid-fields Problem.
- The wire changed in four places, each pinned by the tests:
  - Every JSON body and ReplyStream frame leaves out an absent `T?`, where the generated serde wrote it as null
    (issue 2). `pa_contract::Wire` drops the null members of what it writes; a body that sends null is still read as
    left out. `TranscriptionView.install` is `{"state":"idle"}` again.
  - A 416 from GetAttachment carries `Content-Range` alone, no `Content-Type` or `Content-Disposition`.
  - An upload without `Attachment-Name` is answered 400 invalid-fields `Attachment-Name`, where it was stored with an
    empty name.
  - GetCalendar reads the first of a repeated query parameter, where it answered 400.
- The backend reads its JSON request bodies through the generated types: names, done and archived flags, a Task's
  Project, base, draft and change, a Project draft, a Vault choice, a mail draft and its revision, the erase requests,
  a Feature's action, switch, settings and secret, the Mode catalog, the Harness Settings, the Sync settings and
  token, a position, a batch of messages and the answers to an Approval and to a mail act. The contract makes
  optional what the backend reads as empty or false when it is left out, and SaveModes takes `ModeCatalogInput`, so
  the `ModeCatalog` the clients read stays as strict as it was. `Position.position` and `SyncSettings.intervalMinutes`
  are bounded integer types in the contract (`Ordinal`, `SyncInterval`); the backend calls `validate()` on each
  (issue 3). Four read what the
  backend read before in a way of their own:
  - SendMessages takes `UserMessageInput`, which names an upload by its `attachmentId` alone and has no role or
    interrupted. A client that sends the whole `UserMessage`, as older clients do, is read the same: serde ignores the
    fields the type does not have. Both clients send `UserMessageInput`.
  - AnswerApproval reads its body after the route checks the id, so the enum (issue 5) cannot refuse an unknown choice
    before an id that is not a UUID is answered 404. The one change: such an id with a body that is not an answer is
    404 now, where it was 400. A mail act never checked its id before the choice, so the enum changes nothing there.
  - The Sync token and a Feature secret derive Debug, as every generated type does. The routes destructure them in the
    extractor's pattern, so no value of the type is bound to print, and a body that is not one is answered with the
    field's name, never its value. The secret was a plain String inside the hand-written bodies too.
  - SaveHarness reads `HarnessSettings` and saves its values by their key in `config.toml`. A value of the wrong JSON
    type is answered invalid-fields with its path, where it was invalid-setting with its key, and a field the type
    does not have is ignored, where it was refused as not a setting. A value out of range, or one the backend refuses
    otherwise, is still invalid-setting with its key, which the settings screen highlights. Every field of the type
    is a setting, so "not a setting" is no longer answered over HTTP.
- The ReplyStream event goes through the generated `ReplyEvent` on both Rust sides. The backend writes its frames,
  and the server-rendered page its events, through `Wire::text`, so an absent approval, failure and shortfall is left
  out (issue 2). The terminal
  client reads strictly (issue 5): an event of a kind or failure reason it does not know is skipped, and what is
  stored arrives with the next poll. It skips a CANCELLED reply too, as it did before it knew the reason, and leaves
  out an approval it cannot read, as it shows no Approval card.
- These stay hand-written:
  - transports:
    - the WebSocket of the ReplyStream on both sides, around the path and the 404 that `OpenReplyStream` gives, as a
      channel has no path (issue 9);
    - the bridge from the router to the generated endpoint functions on the backend, and the HTTP transport of both
      clients, as the generated `Handler` and `Call` traits return futures that are not Send (issue 8);
  - the mapping between the domain types and the generated wire types, in `crates/adapters/src/inbound/http/dto.rs`
    and the clients: the contract describes the wire, not the domain;
  - what the TypeScript emitter has to change first: the web client's percent-encoding of path segments (issue 12);
  - the Attachment-Name header and the filename of `Content-Disposition`: they are percent-encoded UTF-8, which the
    contract cannot express, so the side that writes one encodes it and the side that reads it decodes it;
  - out of scope:
    - the control routes of the desktop app (`/desktop/*`): another process serves them, the stack runner of the
      desktop app and of `pa-stack` (`crates/stack/src/control.rs`, a plain listener on loopback port 14174 that
      `vite preview` proxies), not the backend, which they restart and update. Only the web client's
      `DesktopUpdate.tsx` calls them, with its own `DesktopState` and check outcome types. Declaring them in the
      assistant's contract would describe a backend route that does not exist;
    - the outbound adapters' types, which are the wire of other services (Whisper, the model server, Gmail, the
      Extensions), and the stored rows in `persistence`.

Refreshing the captured samples: `make wire-samples` runs the `http_api` suite with `PA_WIRE_CAPTURE` set and
rewrites `crates/adapters/tests/fixtures/wire/samples.json` with `scripts/wire-samples.py`. The script picks among
equal samples with their UUIDs, short ids and times masked, and numbers the UUIDs and short ids it writes, so a run
writes the same file as the one before unless the wire changed.
