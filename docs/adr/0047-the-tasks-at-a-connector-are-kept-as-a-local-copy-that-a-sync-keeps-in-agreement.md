# The tasks at a Connector are kept as a local copy that a Sync keeps in agreement

Amends ADR 0020 and ADR 0041.
Amended by ADR 0077: Linked Calendars are kept the same way.

## Context

- The assistant has its own Projects and Tasks. The client and the model tools read and write only these.
- An Extension reads the tasks at a Connector and writes changes to them (ADR 0046).
- A Task today has no link to anything outside the store, and a deleted Task leaves no record.
- Checked on a Todoist account on 2026-11-18: a read of the changes holds a completed task and names a deleted task
  by its id. A read of everything holds neither. One request per quarter year returns the completed tasks. A request
  for one task answers a completed task and refuses a deleted one.
- The fixed calendar read needs no Approval and writes no Disclosure, because it sends nothing the user said (ADR
  0020, amendment for ADR 0023). The mail prefetch reads with a fixed query in the same way (ADR 0038).
- A Round never acts and is not the place for a write (ADR 0040).

## Decision

A Sync runs in the background on its own interval, outside any Session and outside a Round. It reads the changes
from the Extension and applies them to the local Tasks. A Task that has a counterpart at the Connector is a Linked
Task. The link holds the Connector and the id of the counterpart.

The user connects a Connector on the settings page. The client shows what the Extension reads and what it changes,
and the user confirms. That answer is the user's standing Approval for the Sync. The Extension then has its own
settings: which projects are kept, and how often a Sync runs.

The read is a fixed Lookup. It carries nothing from the conversation, so it needs no further Approval and writes no
Disclosure.

A Sync starts on a notice from the Extension when the Connector can send one, and otherwise on an interval, five
minutes at the start. The model never starts a Sync and never reads the Connector in a turn. It reads the local Tasks.

The user chooses which projects of the Connector are kept. All and none are valid choices. Each chosen project is a
local Project, and its tasks are Linked Tasks. A sub-task at the Connector is a Subtask of its Task. A project that
is archived at the Connector is an archived Project here, and its Tasks are kept. A Task that the user or the
assistant creates in a linked Project is a Linked Task once the writes of ADR 0049 exist. Until then it stays on
this machine, and the client says that it was not sent. A Task in no linked Project stays on this machine. A new
Linked Task goes last in the Rank. The Rank is never sent.

When the user stops keeping a project, the user chooses: its Tasks stay as Tasks that are not linked, or they are
removed with the local Project. The Connector keeps everything. When the user keeps that project again, its tasks
come in as new Linked Tasks, next to the ones that stayed. Nothing is matched. When a local Project already has the
title, the linked Project gets the Connector's name added to its title.

A Sync deletes a Linked Task only when the Connector says that it is gone: the read of the changes names it as
deleted, or the Connector refuses a request for that one task. A Sync deletes at most 50 Tasks. A task that is
absent from a read of everything is not deleted: the Sync asks for that one task, and marks it done or deletes it
by the answer. The user's own answer to remove the Tasks of a project that is no longer kept is not a Sync.

The read is built first. Until the writes of ADR 0049 exist, the user cannot change a Linked Task.

After Erase Everything the next Sync brings the Linked Tasks back.

## Why

- A local copy lets the assistant list, rank and reason about tasks with no call that leaves the machine in a turn.
- The read sends a point in the Connector's own change history and the names of resource types. It holds no
  Personal Data from a Session.
- A read of everything omits completed and deleted tasks. Deleting what is absent would remove every Task the user
  completed elsewhere.
- Erase Everything does not reach what a Connector holds (ADR 0041). The mail summaries return in the same way.
- Building the read first shows that the local copy is correct before a write depends on it.
- Todoist sends a notice only to a public HTTPS address, so its Extension uses the interval. The backend listens on
  loopback.
- Matching tasks when a project is kept again needs a rule for "the same task". Two copies are visible and the user
  can delete one.

## Considered options

- **The model calls the Connector's tools for each question.** Rejected. Each call needs an Approval, the result is
  Connector content, and the task list in the client would stay separate.
- **The Connector's tasks replace the local Tasks.** Rejected. The assistant would have no tasks without a Connector,
  and the Rank has no counterpart there.
- **The Sync runs inside a Round.** Rejected. A Round runs only when the user is idle and never acts.
- **Match by title when a project is kept again.** Rejected. Two tasks can share a title, and a wrong match
  merges two different tasks.
- **Removing the Tasks is the only choice when the user stops keeping a project.** Rejected. The user may want to
  keep working on them here.
- **Erase Everything switches the Connector off.** Rejected. Erase Everything keeps the user's setup (ADR 0041).

## Consequences

- The links and the point of the last read are Personal Data. The chosen projects are setup. Erase Everything
  holds the Sync as it holds a Round.
- The completed tasks from before the first Sync are not read. The request for them exists and can be added.
- A Task and a Project in the contract with the client say whether they are linked. The client asks for the Tasks
  again after a Sync.
- Two Linked Tasks can have one title. The model tools refuse a title that two Tasks share. This needs a way to
  name one of them.
- Priority, labels, sections, assignees and the time of day of a Connector's task are not kept.
- A Subtask and an archived Project are new in the local model. They exist for a Task that is not linked too.
- A task that repeats follows ADR 0050.
