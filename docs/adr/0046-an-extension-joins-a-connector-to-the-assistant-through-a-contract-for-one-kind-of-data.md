# An Extension joins a Connector to the assistant through a contract for one kind of data

Amends ADR 0022.
Amended by ADR 0050: the completion returns the task, and a removed task has a reason.
Amended by ADR 0051: the Extension keeps its token in its own storage in the database, not in an environment variable.
Amended by ADR 0069: a task Extension is a Feature, set up on the Features page.
Amended by ADR 0077: a second contract, for calendars, and one Extension serves several calendars.
Amended by ADR 0094: a user-added MCP server whose tools the model calls is allowed, over HTTP.
Amended by ADR 0093: an Extension says whether its Connector is shared with a team, and one can refuse every delete.
Amended by ADR 0096: mail has no Extension; each mail account is a Connector that serves the same mail tools.

## Context

- The user keeps their tasks in an outside task manager and wants the assistant to work with them. Mail and the
  calendar have the same need later.
- A Connector today is reached through one port that takes a tool name and arguments and returns text (ADR 0020,
  ADR 0021). It serves a tool call the model makes. It cannot return typed items, the changes since a point, or a
  deleted item.
- ADR 0022 says that only Connectors that we ship exist, and names the condition to open this again: Approval and
  Disclosure have been in use. They have been in use since.
- Which task manager, mail client or calendar a user has is the user's choice. The assistant cannot ship one for
  each.
- MCP, revision `2026-07-28`, has tools and resources. It has no change set, no record of a deleted item and no key
  that makes a repeated write safe. An update notice carries only an address.

## Decision

The assistant defines one contract for each kind of data it keeps a copy of. An Extension implements one contract
for one Connector. The first contract is for Tasks, and the first Extension is for Todoist, built into the backend.

The contract for Tasks has one read and four writes. The read returns the tasks and projects that changed since a point
the Connector names, the ids of the deleted ones, and the next point. A task names its project and, for a
sub-task, its parent task. A project says whether it is archived. The read says when it returns everything. The writes
complete, change, create and delete one task. Each write carries a key, and a repeated write with the same key
changes nothing. A change names, next to each new value, the value both sides last agreed on, so an Extension whose
Connector has no such key can skip a write that was already carried out. A write answers the task as the Connector
now has it, or that it is gone.

A later Extension that we do not ship is a separate program. The backend starts it and calls the same contract over
stdio. Such an Extension can also send the result of the read to the backend unasked, over an endpoint that takes a
token for that Extension.

The tools the model calls in a turn stay as they are (ADR 0021). An Extension is not offered to the model.

Each Extension is a module of its own: a crate that holds its code, its configuration and its tests. The core
names no Connector. An Extension describes itself with an id, which a link stores, and a name, which the user
reads. The place where the app is put together lists the Extensions it ships, and that list is the only code
outside an Extension's crate that names it. Each listed Extension has its own Sync, its own settings and its own
connect answer, and two can be connected at the same time. A test fails when a Connector's name appears in the core.

## Why

- A contract for each kind of data keeps the assistant's own model complete: every Extension must deliver the same
  items, whatever the Connector holds.
- A built-in first Extension tests the contract before a boundary between two programs fixes it.
- A separate program in any language can implement five calls. The backend stays the only caller of the outbound
  port for its own Extension, and a separate program keeps its own list of hosts, as the mail Connector does.
- A key on each write lets the backend send a stored change again after a failure without a second task.

## Considered options

- **MCP as the contract.** Rejected. The change set, the deleted items and the write key would be our own tools with
  a fixed schema. MCP would only carry them.
- **One contract for all kinds of data.** Rejected. A task, a mail and an event share no fields. A common contract
  would be a tool call again.
- **A Todoist adapter with no contract.** Rejected. A second task manager would need changes to the Task services.
- **Extensions as WebAssembly modules.** Rejected for now. The host needs an interface for every permission before
  the first Extension runs.
- **An endpoint the Extension pushes to as the only path.** Rejected. Todoist sends a webhook only to a public HTTPS
  address, and the backend listens on loopback.

## Consequences

- "Only Connectors that we ship exist" (ADR 0022) ends when the first separate Extension runs. Until then it holds.
- A user-added MCP server whose tools the model calls is a separate decision. This ADR does not allow it.
- The endpoint for a separate Extension needs a token. The backend has no authentication today, and a request with
  no `Origin` header passes.
- A contract for the calendar or mail is written when the first Extension for it is built. The fixed calendar read
  (ADR 0023) and the mail Connector (ADR 0022) stay until then.
- Adding a task manager needs a new crate, one entry in the list of shipped Extensions and its section in the
  configuration. Nothing in the domain, the services, the HTTP contract or the client changes.
- The HTTP routes of a Sync take the Extension's id, and the settings page shows one section for each listed
  Extension, written from its name.
- An Extension that stored rows name but the build no longer lists is shown by its id. A change to one of its Tasks
  stays here, and the user can disconnect it.
- The core still expects this of every Connector: a delete takes the sub-tasks with it, an id is unique among the
  tasks and sub-tasks of one Connector, and a sub-task names its parent by id.
- The Todoist read uses `POST /api/v1/sync`. Todoist has announced a rework of that endpoint. The Extension is the
  only code that changes with it.
