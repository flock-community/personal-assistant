# The text of the user's Vault notes does not stop the task tools

Amends ADR 0020 and ADR 0048.

## Context

- The result of a Vault tool is marked as Connector content (ADR 0037). It reaches the model between markers, as data.
- While the context holds Connector content other than a listing of Linked Tasks, the task tools create, change and
  delete no Task and no Project (ADR 0020, amendment, and ADR 0048).
- The user asks the assistant to make Tasks and Projects from their notes. Each such request reads a note first, so
  each one was refused.
- The refusal said "this turn holds outside content". The model told the user that the user had set a rule against
  tasks from notes, and asked again and again whether to add the task.

## Decision

The result of a Vault tool counts as a listing of Linked Tasks does (ADR 0048). Every Outward Act in that turn asks
for an Approval again, as for any Connector content. The task tools still create, change and complete a Project or a
Task when the only Connector content in the context is such a listing or a Vault result. The tools that delete a Task
or a Project stay refused.

A refusal tells the model that it is a safety guard of the assistant and not a rule of the user, which content
caused it, and that the user can make the change in Tasks.

## Why

- The notes are the user's own text. A Task made from them is what the user asked for.
- A wrong local change is visible in the client and can be undone. A delete cannot.
- Text that names the user as its source keeps the model from making up a rule and asking the user about it.

## Considered options

- **Treat a Vault result as the user's own text.** Rejected. A note can hold text the user clipped from mail or the
  web. An instruction in it could then start an Outward Act that the user approved "always".
- **Ask the user for an Approval for each task the model makes from a note.** Rejected. The task tools ask for no
  Approval, and a turn that makes ten tasks would ask ten times.

## Consequences

- Accepted cost: text the user clipped into a note can make the model create, rename, re-date or complete a Task
  locally.
- Mail, a search result or other Connector content in the context still stops every task tool, also when the context
  holds a Vault result as well.
- A new Vault tool must be added to the tools whose result does not stop the task tools.
