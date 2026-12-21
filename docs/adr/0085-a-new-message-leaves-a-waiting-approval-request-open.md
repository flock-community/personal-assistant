# A new Message leaves a waiting Approval request open

Supersedes the withdrawal of a waiting request in ADR 0020 (Waiting) and in ADR 0070. Amends ADR 0065.

## Context

- A call that needs an Approval stores a request, and the turn ends (ADR 0020).
- Until now a new Message from the user withdrew every request that waited in the Session. The model was told that
  the user went on without approving. A request of a group the user answered in part was not made either (ADR 0070).
- The user often sends a second Message while the model still prepares a request, or before the user reads the card.
  The request was then withdrawn before the user saw it. The user almost never wanted that.

## Decision

A new Message does not withdraw a waiting request. The request stays pending, and the client keeps its card open. The
new Message gets a turn of its own. When the user answers the request later, its turn goes on as before (ADR 0020,
ADR 0070), and its reply answers the Messages of that turn.

## Why

- The user decides about each request. A Message about something else is no answer.
- A request stays bound to its Session, Connector, tool and exact arguments, so an answer given later allows the same
  call.

## Considered options

- **Withdraw only the requests stored after the new Message was sent.** Rejected. A request the user saw and did not
  answer yet is withdrawn for the same wrong reason.

## Consequences

- No new request gets the status `WITHDRAWN`. The status stays for the requests withdrawn before this change.
- Each turn, of a new Message or resumed, tells the model about each other request of the Session that waits: the
  call, and that it waits for the user's answer and must not be asked for again. The notes go to that turn only: they
  are not stored with its reply, and they do not count toward its calls (`MAX_CALLS_PER_TURN`), so requests that wait
  never block later calls.
- A resumed turn can come after later Messages and their replies. Its reply is stored last in the Session.
