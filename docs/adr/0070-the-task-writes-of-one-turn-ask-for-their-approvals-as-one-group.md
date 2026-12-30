# The task writes of one turn ask for their Approvals as one group

Amends ADR 0065 and ADR 0020.
Amended by ADR 0085: a new Message leaves the group open.
Amended by ADR 0086: in auto mode, `create_project` and `create_task` ask no Approval.

## Context

- In a tainted turn each call of a task tool that writes asks for an Approval Once (ADR 0065). The request ends the turn,
  and the turn goes on after the user answers (ADR 0020).
- The model makes one call at a time. "Make tasks from my note" makes one card for each Project and Task, and the model
  asks for the next write only after the user answered the card before.
- One turn allows 4 calls. A plan of five Tasks does not fit in one turn.
- Each Approval holds for the exact request shown (ADR 0020). The user must see each write before it happens.
- ADR 0065 named a batch tool as the next step. A batch tool needs one new tool with a nested schema, and its one
  request holds many writes, so a single write cannot be denied.

## Decision

In a tainted turn a task write that asks for an Approval does not end the turn. The request is kept, and the model is
told that the change waits for the user's approval with the other task changes of the turn. The model then asks for the
next write. The turn ends when the model asks for anything else: a reply or another call. That reply or call is not
used and is not streamed. Every request the turn kept is stored and shown, and they form one group: each request names
the first one as its `group`. Each request stays its own Approval, with its own arguments, line of what it does, and
answer. The client shows a group as one card, with "Allow all", "Deny all" and a Deny for each change. The turn goes on
once the user answered every request of the group. The writes the user allowed then run in the order asked, and the
model is told the result of each, or that the user declined it.

A new Message leaves the requests of the group open (ADR 0085).

Task writes do not count toward the 4 calls of a turn. One turn runs or asks for at most 20 task writes.

## Why

- One request of the user gives one card, and the user answers it once.
- The user still sees each write, with its exact arguments, before it happens, and can deny one write and allow the
  others.
- Nothing new for the model: it calls the tools it knows, one at a time.
- A task write stays on this machine, so more of them in one turn add no Disclosure and no outside call.

## Considered options

- **A batch tool that creates several Projects and Tasks in one call.** Rejected. A nested schema is harder for a small
  model, one request holds many writes and cannot be denied in part, and the tools for one write stay next to it.
- **Send every call of one model message at once.** Rejected. The model port gives one call per message, and the
  adapters would all change.
- **Group the requests in the client only.** Rejected. The turn ends at the first request, so there is only one request
  to group.

## Consequences

- The `approvals` table has a `group_id` column. A request stored before it is its own group.
- `ApprovalRequest` in the contract carries `group`.
- The model writes a reply after its last task write that nobody sees. It replies again after the answers.
- A lookup the model asks for after a task write in the same turn is asked again after the answers.
- An answered request whose group the user left with a new Message keeps its answer in the client, but nothing is
  written.
