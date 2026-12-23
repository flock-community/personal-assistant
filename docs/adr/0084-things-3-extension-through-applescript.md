# Things 3 Extension through AppleScript

## Context

- The user keeps tasks in Things 3 on macOS and wants the assistant to read and write them (ADR 0046).
- Things 3 stores its data in a SQLite database on this machine, but the schema is undocumented and changes between versions.
- Things 3 offers a URL scheme (`things:///`) for one-way write automation and a JXA (JavaScript for Automation) scripting interface over `osascript` for both reads and writes.
- Things 3 has no server API and no Things Cloud client library with a stable contract.
- osascript is a macOS-only tool. Linux and Windows cannot run it.
- Things 3 has no change feed. It does not report what changed since a point.
- Things 3 JXA exposes no recurrence rule for repeating to-dos.
- Things 3 has no idempotency key for writes.
- Things 3 to-dos live in projects, in the Inbox or in areas. Areas are organisational containers with no task-level equivalent in the port contract (ADR 0046).

## Decision

The Things 3 Extension reads and writes Things 3 through JXA/osascript only, using the `pa-things` crate. It never reads the SQLite database.

The Extension is macOS only. On other platforms `osascript` is not found and every call returns an error that names this.

No credential is needed. At startup the Extension stores a marker under the TOKEN_KEY key so the Features page shows the Connect button without asking the user to enter a token.

Every read returns everything (`everything = true`). Things has no change feed, so `since` is ignored and the returned point is the constant `"all"`. The core removes any linked item absent from the full read.

**Project mapping.** Things projects (open) become non-archived remote projects. Completed and canceled projects become archived remote projects. Things areas are not surfaced as projects; their to-dos join a synthetic Inbox project. The synthetic Inbox project has the fixed id `"things-inbox"` and the name `"Inbox"`. It always appears first in the returned project list. To-dos with no project (inbox to-dos) and to-dos whose only container is a Things area are placed under the synthetic Inbox project.

**To-do mapping.** The `title` field maps to `title`, the `notes` field maps to `description`, and the `due_date` field maps to `due`. Completed and canceled to-dos are mapped with `done = true`. Checklist items (sub-tasks) are ignored; Things to-dos are always top-level (`parent = None`). Recurrence is not reported (`repeats = None`): JXA exposes no rule.

**Logbook.** The logbook (recently completed and canceled to-dos) is included in every read. Items that fall out of the logbook after the user's configured period appear absent from the next full read and the core removes them as deleted items.

**Writes.** Things has no idempotency key. Each write reads the current state of the to-do first. `complete`: skips the write when the to-do is already in the requested state. `change`: skips each field whose current value already matches the requested new value (`change.field.now`). `create`: checks for an open to-do with the same title in the same project created on today's date (date-level precision only; minute-level detection is not possible through JXA) before creating a new one. A retry on a later day will create a second to-do. `delete`: moves the to-do to Things Trash; a NotFound result counts as deleted.

**Declared capabilities (ADR 0050).** The Extension has no changes-since point (every read returns everything). It cannot give the reason for a removed item (it reports `Removal::Unknown` indirectly through the absent-item mechanism of `everything = true`). It does not report recurrence.

## Why

- JXA is the only stable, documented automation interface for Things 3 that supports both reads and writes.
- The SQLite database schema is undocumented and version-dependent; reading it would break silently on any Things 3 update.
- Things Cloud has no public API.
- Always returning everything is correct because Things has no change history. The core handles the removal of absent items when `everything = true`.
- Storing a fixed marker under TOKEN_KEY at startup avoids changing the core: the Features page shows the Connect button once a token (or any value) is stored, and Things needs no real credential.

## Considered options

- **Read the SQLite database directly.** Rejected. The schema is undocumented and may change with any Things 3 update.
- **Use the Things URL scheme.** Rejected. It is write-only; reads are not possible through it.
- **Use the Things Cloud API.** Rejected. No public API exists for Things Cloud.
- **Return `everything = false` with a fake point.** Rejected. Things has no change history, so a fake point would cause the core to miss removed items.

## Consequences

- The Extension only runs on macOS. The binary compiles on all platforms; other platforms receive an error on the first call.
- Every Sync reads all to-dos in all kept projects. For large Things libraries the read is slower than a change-based read.
- Create retries may produce duplicate to-dos when the retry happens on a different day, or when two open to-dos with the same title exist in the same project on the same day.
- The JXA calls that require checking on a real Mac: `projects()`, `todos(ProjectId)`, `list(Inbox)`, `list(Logbook)`, `todo(id)`, `complete(id)`, `reopen(id)`, `update_todo(id, change)`, `add_todo(new)`, `delete(id)`.
