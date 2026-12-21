# In auto mode the model creates Projects and Tasks without an Approval

Amends ADR 0065 and ADR 0070.

## Context

- In a turn that holds Connector content, each task write asks for an Approval Once (ADR 0065). The writes of one turn
  ask as one group (ADR 0070).
- "Make tasks from my note" or "make tasks from this mail" gives a card for every Project and Task. The user answers
  each card before anything is created.
- A Project or a Task is local. It stays on this machine and leaves no Disclosure. The user sees it in the Tasks tab
  and can delete it there.
- A new Task in a Linked Project reaches the Connector only after its own Approval (ADR 0049).
- A reply links every Task its calls created (ADR 0071).
- The Harness Settings hold the switches the user changes in the client (ADR 0036).

## Decision

A Harness Setting `approvals.auto_mode`, off by default, is auto mode. The client shows it as "Auto mode" on the
settings page. In auto mode, `create_project` and `create_task` (also a subtask) run at once in a turn that holds
Connector content, as in a turn that does not. Every other task write still asks as ADR 0065 and ADR 0070 say. Every
Connector call, every Vault change and every Outward Act still asks as before. The Tasks a turn created are linked
under its reply, as every created Task is (ADR 0071).

## Why

- The user who asks for many Tasks from a note or a mail gets them without a card for each.
- A created Project or Task changes nothing that existed. It stays local, and the user can delete it.
- A change, a completion or a delete can lose the user's data, and a mail leaves the machine. These keep their
  Approval.
- One switch in the settings page reuses the storage, the API and the page of the Harness Settings.

## Considered options

- **Record each write as an Approval that is already allowed.** Rejected. The client shows only the requests that wait,
  so a stored answer adds no view. The links under the reply already show what was created.
- **An "always" for the task tools.** Rejected. ADR 0065 offers Once and Deny only, and an "always" for every task write
  also covers deletes.

## Consequences

- With auto mode on, text from a note, a mail or a search result can make the model create Projects and Tasks. The user
  accepts this when they switch it on. A created Project gets no link under the reply; the user finds it in the Tasks
  tab.
- A turn that creates and deletes asks only for the delete. The creates run before the user answers it.
- We open this decision again when the user wants other writes in auto mode, or a view of what auto mode did.
