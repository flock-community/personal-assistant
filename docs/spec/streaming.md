# Streaming replies

This spec defines how a reply reaches the client while the model writes it, and the two meters shown with it: tok/s and the context bar.

Labels: the events and the meters are **foundation**. The WebSocket is **throwaway**: a push channel that also reaches a closed app (Web Push, ADR 0011) replaces the socket, not the events.

## Why

Today the client polls `GET /sessions/{id}` every 3 seconds and shows a reply only once it is whole and stored. On a warm model a short reply takes a few seconds to write; on a cold one, loading the model comes first. The reply appears as soon as it is stored, but the user sees nothing until that point.

Streaming shows the first words as soon as the model writes them. The reply is no faster to finish, but the wait before something happens drops to the time before the first token.

## What the user sees

- **The draft.** While the model writes, the reply shows under the user's message, drawn as the reply it will become, with a caret where text arrives. It gives way to the stored reply once that is on screen. The text never blinks out in between.
- **Markdown while it streams.** Markup the model has opened but not closed renders as what it will be. `**bold wo` shows bold while the word is still arriving. An open code fence shows as code, and a link whose address is still arriving shows as its text. An opener with nothing after it yet (`**` at the very end) is not drawn. The stored reply renders as written.
- **The meters**, as maat shows them, above the composer:
  - `context 34% ▰▰▰▱▱▱▱▱`: the share of the context window the reply's prompt took, in eight cells. Calm below 50%, a warning from 50%, full from 80%. The number is shown next to the colour, so the colour is never the only signal.
  - `23 tok/s`: how fast the model writes, its decode speed. Loading a cold model, processing the prompt and running a call do not count against it.
  - Both update live while a reply streams, and keep the last reply's values until the Session changes.

Time to first token is logged on the server (`firstTokenMs`), not shown.

## Contract

In `session.ws`: `ReplyEvent`, `ReplyEventKind`, `ReplyStats` and `channel ReplyStream -> ReplyEvent`.

| Kind | `text` | When |
|---|---|---|
| `SNAPSHOT` | The reply so far | A client connects while a reply is being written |
| `DELTA` | The next piece, to append | The model wrote a piece |
| `DONE` | The stored reply, whole | The reply is stored; `GetSession` returns it from now on |
| `FAILED` | Empty | The reply failed before it was stored. What was streamed is void. Also sent to a client that connects when a Message has no reply and none is queued or running: the reply failed earlier, or the backend stopped before it was stored |
| `APPROVAL_NEEDED` | Empty, with `approval` set | The model asked for a call that leaves the machine, and the turn ended without a reply (ADR 0020). What was streamed is void. The user answers with `AnswerApproval`; the reply then streams as usual |

`answers` names the user Messages the reply answers, as on `AssistantMessage`. `stats` carries `promptTokens`, `completionTokens`, `window` and `tokensPerSecond`. Until `DONE`, `promptTokens` is the backend's estimate, each piece counts as one token, and `tokensPerSecond` is the pieces over the time since the first. At `DONE` the model's own `usage` counts replace them when it reports them, and `tokensPerSecond` becomes the decode speed of the model turn that wrote the reply, thinking and calls included: llama-server's `timings` (`predicted_n` over `predicted_ms`), or else the generated tokens after the first over the time from the first generated event (text, thinking or a piece of a call) to the last, as the backend clocks them.

**Transport.** A Wirespec channel names no transport and no path, so the handshake is the endpoint `OpenReplyStream` next to the channel: `GET /sessions/{id}/stream`, answered with the upgrade (101), or 404 with a Problem when the Session does not exist. Both sides take the path from the generated endpoint code, and the backend answers its 404 through it; the terminal client stops following a Session the backend refused that way. A browser's WebSocket cannot read a refused handshake, so the web client sees the 404 only as a close and reconnects with its backoff. The socket itself is transport, written on each side around the generated types: the `reply_stream` route on the server, `reply-stream.ts` in the client (a `ReplyStream.Listener` over the socket), and the terminal client's follower. The Vite proxy forwards it (`ws: true`).

**Origin.** A browser opens a WebSocket to any origin, so the server checks it. `streaming.allowed-origins` lists the dev server, `vite preview` and the tailnet name `tailscale serve` fronts them with. Any other page gets a 403 and cannot read the conversation.

## The stream is a view

The stored reply is still the one `GetSession` returns, and the poll stays: it is how a reply reaches a client that was asleep (ADR 0011). A socket that never opens, whether from an older backend or a proxy without WebSocket support, costs the live text and the meters, nothing else. On `DONE` the client polls at once rather than at the next tick.

A dropped socket reconnects with a backoff (1, 2, 5, then every 15 seconds). The server then sends a `SNAPSHOT` of a reply still being written, `FAILED` for Messages whose reply was lost (its `failure` is `OTHER`: the reason is not kept), and nothing otherwise. On each (re)connect the client drops a draft still being written, since a `SNAPSHOT` restores it if the reply still is, and polls once. So a `FAILED` or `DONE` missed while the socket was down leaves no stale draft.

Each client sends on its own thread, in order. The reply thread only queues an event, so a stalled phone never holds back the model's output or the other clients. A client that falls 2,000 events behind is closed; it reconnects and gets a `SNAPSHOT`.

Extraction, Consolidation and summaries do not stream: nobody watches them.

## Model side

The reply asks the engine for `stream: true` with `stream_options.include_usage`, and reads the server-sent events. llama-server and oMLX send one token per event. A server that ignores `stream` and answers with one JSON body gives one piece, so it still works, without the live text. A stream that ends without `[DONE]` or a `finish_reason`, or that carries an error event, is a failed reply: `FAILED` goes out and nothing is stored, as when the model is unreachable. So is a model call that runs longer than 10 minutes, and a turn in which the model wrote nothing and made no call. A turn that made calls and then wrote nothing stores a line that says so, because a Retry would make the calls again. The same holds when storing the reply fails. The oMLX `Warning` header check (ADR 0005) runs on the streamed response too.

The single egress chokepoint (ADR 0002) is unchanged: the streamed reply goes through the same `ModelGateway`.

## Logging

Threat model, logging requirement 1: identifiers, counts and timings only. The reply log line gains `promptTokens`, `tokensPerSecond` and `firstTokenMs`. A dropped event logs the socket id and the exception type, never the text.

## Not in this slice

- Web Push, and a stream that reaches a closed app.
- Streaming Extraction output, or showing Extraction progress.
- A persisted metrics history (maat's daily rollup).
