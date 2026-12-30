# The user is told when the model server has no memory for the model

## Context

- oMLX loads a model only when it fits under a dynamic memory ceiling: the memory it can free at that moment. When the
  model does not fit, oMLX answers 507 and loads nothing. The body names the model size and the ceiling in GB.
- Other programs on the machine hold memory. The same request can fail at one time and succeed later.
- Until now the gateway reported a 507 as "oMLX replied 507". The client was told that the reply failed, and not
  why.
- Extraction, Consolidation, the embedding backfill and the Notebook also call the model. A 507 there was only in the
  log. A pending Extraction ran again only at the next start (ADR 0015).
- The threat model, logging requirement 1, keeps response bodies out of errors and logs, because a body can carry
  model output.
- oMLX lists, at `/v1/models/status`, an estimate of each model's size and the current ceiling, in bytes. It loads no
  model to answer.

## Decision

The gateway reports a 507 as a refusal for memory, with the two sizes from the body. The backend keeps the last
refusal until a chat call succeeds or the user switches model. A failed reply tells the client why. The client shows
the sizes, offers the served models that fit, and lets the user ask for the reply again. The model health endpoint
shows the refusal and the count of waiting background work. That work runs again when a chat call succeeds, when the
user switches model, and every minute while the refusal stands.

## Why

- The user can act on a refusal for memory: close other programs, pick a smaller model, or try again. A generic
  failure gives no action.
- The two sizes are numbers. They carry no model output. The gateway reads them from the 507 body and drops the text,
  so logging requirement 1 holds.
- The sizes from `/v1/models/status` let the backend name a model that fits before the user tries it. The sizes that
  refusals name are the fallback for a server that does not list sizes.
- A 507 comes back before oMLX loads anything, so a try every minute costs little.
- A retry is an explicit request for the failed Messages. The Message ids stay the idempotency key: a Message that has
  a reply, or that waits on an Approval, is not answered again.

## Considered options

- **Probe each model with a low ceiling to learn its size.** Rejected. The ceiling is a server setting. Changing it
  affects every other request, and oMLX already lists its size estimates.
- **Forward the 507 text to the client.** Rejected. It puts body text on the wire and in the stream, which logging
  requirement 1 excludes.
- **Sizes in configuration.** Rejected. The list goes out of date when a model is added to the model directory.
- **A memory gauge that polls before each send.** Rejected for now. The user asked for an indicator on failure only.

## Consequences

- `ModelError` has an `OutOfMemory` variant. The ReplyEvent of a FAILED reply carries a `failure` reason and, for a
  refusal for memory, a `shortfall`.
- The contract has `GET /models/health` and `POST /sessions/{id}/retry`.
- A pending Extraction checks the store before it runs, because the backlog can queue it more than once.
- llama-server does not answer 507 and lists no sizes. With llama-server the indicator never shows.
- We open this decision again when oMLX changes the wording of its 507 body or the shape of `/v1/models/status`.
