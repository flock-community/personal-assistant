# A task write in a turn with Connector content asks for an Approval

Amends ADR 0020. Supersedes the refusal of task writes in ADR 0020 (amendment) and in ADR 0048.
Amended by ADR 0070: the task writes of one turn ask as one group, and they do not count toward the 4 calls of a turn.
Amended by ADR 0085: a new Message leaves a request open.
Amended by ADR 0086: in auto mode, `create_project` and `create_task` ask no Approval.

## Context

- A turn is tainted while Connector content is in the assembled context or in a result of this turn (ADR 0020,
  amendment). Connector content is a Vault note, a mail, a search result, a listing of Linked Tasks, or the Latest
  developments written from mail (ADR 0040).
- Until now the task tools refused every write in a tainted turn. A listing of Linked Tasks was the exception: after
  one, the tools wrote but did not delete (ADR 0048).
- The user asks "make tasks from my note X". The model reads the note, so the turn is tainted, and the task tools
  refused. The user got no Tasks.
- A note, a mail or a shared task can hold text that someone else wrote, with instructions in it. Such text must not
  write a Task by itself.
- The Approval flow exists: the request is stored, the client shows a card, the turn ends, and it continues after the
  user answers (ADR 0020). The Vault asks Once for each change and shows what changes (ADR 0064).

## Decision

In a tainted turn, each call of a task tool that writes asks for an Approval. The tools that write are
`create_project`, `create_task` (also a subtask), `edit_task`, `mark_task_done`, `delete_task`, `edit_project`,
`archive_project` and `delete_project`. The request offers Once and Deny. It carries `tasks` in the place of the
Connector name and the tool name as the model calls it. The card shows the arguments and one line that says what the
write does, such as `+ Create task 'Paint the hall' due 2026-10-01` or `- Delete project 'Garden'; its tasks stay,
without a project`. That line is for display only; the arguments stay the authority.

When the user approves, the write runs and its result goes to the model. When the user denies, nothing is written and
the model is told "The user declined this change, so nothing was changed.", with the user's reason when there is one.
A request the user does not answer stays open as any other (ADR 0085).

In a turn that is not tainted, the task tools write at once, as before. `list_tasks` never asks.

The special case of ADR 0048 goes: a listing of Linked Tasks taints the turn like any other Connector content.

## Why

- The user can still make Tasks from a note or a mail, and sees each write before it happens.
- Text from outside cannot write a Task without the user.
- One rule for all Connector content is simpler than a list of trusted tools, and the Approval makes the delete
  refusal of ADR 0048 unnecessary.

## Considered options

- **Trust Vault notes as the user's own text.** Rejected. A note can hold text the user pasted from elsewhere, and
  Syncthing brings in notes from other devices.
- **Keep the refusal.** Rejected. The user cannot make Tasks from a note.
- **One Approval for a batch of writes.** Rejected for now. The model makes one call at a time, so a batch needs a
  new tool and a new card.

## Consequences

- After a listing that holds a Linked Task, a task write asks Once. Before, it wrote at once (ADR 0048). This adds
  cards for users with a linked task manager.
- Each write asks once, so "make five tasks from my note" asks five times. One turn allows 4 calls.
- No Disclosure is written for a task write: nothing leaves the machine. A write to a linked Project still reaches the
  Connector only after its own Approval (ADR 0049).
- We open this decision again when many cards for one request become a burden; a batch tool is the next step.
