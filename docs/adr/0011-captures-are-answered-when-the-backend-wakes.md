# Captures are answered when the backend wakes

## Context

- The backend runs on a laptop that sleeps. A capture can wait hours before the backend receives it (ADR 0010).
- The client accepts input while the backend is unreachable and holds it in the capture buffer (ADR 0010).
- A reply must belong to a conversation, so the system needs a name for the conversation that a late capture joins.
- The glossary defined a session as one continuous stretch of sparring. A conversation that the user leaves and returns to does not match that definition.
- The user wants several conversations with the assistant at the same time, and wants to see them in the client.
- An inference that the user cannot correct stays wrong. ADR 0007 refuses automatic entity resolution for this reason.
- A model may rewrite a Message from the user once, when it extracts a fact. The threat model states this.

## Decision

The backend answers a capture when it receives it. It does not wait for the user to open the app.

A session is the addressable conversation. The user opens it and closes it, may leave it and return to it, and may have several open at the same time. The server mints the session id. A session closes only when the user closes it.

A capture that arrives without a session joins a session that the server mints for it, with a start that precedes the capture time. The server never chooses an existing session for a capture.

## Why

- The user captures a thought away from the desk and wants an answer. A reply that waits for the next app open removes the value of the capture.
- The user closes a session. A timeout would decide for the user that they had finished. The system computes the intent of a session at close and stores it as a fact, so a wrong close writes a wrong fact that the user does not see.
- The server owns identity. The client has no connection to the server when it captures, so it cannot hold a session id at that time.
- A server that chooses an existing session for a capture makes an inference about the user that the user cannot correct. ADR 0007 refuses this class of inference.

## Considered options

- **Record captures and reply only when the user next spars.** Rejected. The assistant is then unreachable in the case that the capture feature exists for. The risk that this avoids, a queue of stale replies, is removed by one reply for each batch.
- **Close a session after a period of inactivity.** Rejected. See Why.
- **Choose the session for a capture from its content or its time.** Rejected. See Why. Near-duplicate sessions are accepted debt and are labelled throwaway.
- **Merge the captures of one batch into one text.** Rejected. A model may rewrite a Message from the user once, at fact extraction. A list is not a rewrite and costs nothing.

## Consequences

- **Contract.** A capture carries `messageId`, minted by the client and already the idempotency key of ADR 0010; `authoredAt`, the capture time on the client; and `clientGroupRef`, an optional opaque client value that marks captures as one group. A first batch carries no `sessionId`; the server mints one and returns it. The server maps one `clientGroupRef` to one `sessionId` and returns it. The client then replaces its local group with that id. These fields are a requirement on the Wirespec contract in `server/src/main/wirespec/`. The contract itself is written with the first slice through the layers.
- **One reply for each batch.** Five captures from one walk are stored as five Messages and shown in order, unchanged. The assistant replies once for each session for each drain, with all of them in view.
- **Capture time, not arrival time.** The assistant sees `authoredAt` and writes the reply against it, as a dated record.
- **A capture that the user never spars over is still stored**, as a Message from the user with provenance `asserted`. Whether fact extraction runs over it is a separate decision.
- **Web Push carries "the assistant has replied".** This changes what ADR 0010 states that it carries. Nothing depends on it.
- The client gains a list of sessions, because several can be open. That list is part of the replaceable client (ADR 0009). The session id in the contract is foundation.
- A session that the user never closes stays open. Only the intent of the session depends on the close.
- Hardware that stays awake is a recommendation for the user who wants the assistant to answer at once. It is not a requirement.

## Amendment: close-time processing after 30 minutes of inactivity

A session that the user leaves open never gets its intent and decisions computed, so nothing from it reaches recall. After 30 minutes without a Message from the user, the backend computes the close-time Facts of the session (ADR 0012). The session stays open, and the user can return to it. When the user sends another Message and the session is inactive again, or when the user closes it, the backend computes the close-time Facts again and they replace the earlier ones.

This keeps the rejection of a timeout close in Considered options. The 30 minutes start processing; they do not end the session. A wrong result is replaced at the next computation, which removes most of the risk that the rejection names. The 30 minutes are a configuration value.

## Amendment: the contract moved (ADR 0027)

The Wirespec contract is `rust/contract/session.ws`.
