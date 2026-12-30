# The text of a Linked Task does not stop the task tools

Amends ADR 0020.
Superseded in part by ADR 0065: in a tainted turn every task write asks for an Approval, also after a listing of
Linked Tasks, and the delete refusal goes.

## Context

- The title and description of a Linked Task come from a Connector (ADR 0047). Someone other than the user can have
  written them, for example in a shared project.
- A turn is tainted while Connector content is in the assembled context, and the taint lasts until that content
  leaves the window (ADR 0020, amendment). In a tainted turn the model tools change no Project and no Task.
- The model lists the Tasks to answer "what is on my list today". If that listing tainted the turn, the model could
  change no Task for the rest of the Session window.

## Decision

A listing that holds a Linked Task is marked as Connector content, and so is the answer of `create_task` that names the
Projects when the one asked for is unknown and one of them is linked. Both count as such a listing. Every Outward Act in
that turn asks for an Approval again, as for any Connector content.

The task tools still create, change and complete a Project or a Task when the only Connector content in the context
is such a listing. The tools that delete a Task or a Project stay refused.

## Why

- The user decided that text from the Connector may lead to a change of the local Tasks. Tasks the model cannot
  act on are of little use.
- A wrong local change is visible in the client and can be undone. A delete cannot.
- A change the model makes to a Linked Task reaches the Connector only after an Approval (ADR 0049), so injected
  text cannot change the Connector by itself.

## Considered options

- **Treat a listing like any Connector content.** Rejected. One listing would block every task tool until it leaves
  the window.
- **Treat a Linked Task as the user's own text.** Rejected. An instruction in a shared task could then start an
  Outward Act that the user approved "always".
- **Show the model only the titles the user wrote.** Rejected. The model could not answer about the user's tasks.

## Consequences

- Accepted cost: text in a Connector's task can make the model create, rename, re-date or complete a Task locally.
- Mail or a search result in the context still stops every task tool, as before.
- The listing must say for each Task whether it is linked, so the rule can tell the two apart.
