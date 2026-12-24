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

No credential is needed. `ExtensionDescription::no_credential` is `true`; the core treats the extension as having a credential already, shows the Connect button without asking the user to enter a token, and records `connected_at` on Connect without requiring a TOKEN_KEY entry.

Every read returns everything (`everything = true`). Things has no change feed, so `since` is ignored and the returned point is the constant `"all"`. The core removes any linked item absent from the full read.

**Read.** One osascript call (`open_snapshot.js`) returns all open to-dos and all projects. It reads the five lists (Anytime, Someday, Upcoming, Inbox, Today), then each project and each area for the to-dos no list showed, such as the ones set to Someday inside a project. A list whose to-dos were all seen already is not read in full. Only open to-dos are returned; completed and canceled to-dos are excluded. Trash and Logbook are excluded entirely. Deduplication is done inside the script with a map of ids already seen, which starts with the project ids. Each list is read one property at a time for all its to-dos, not one to-do at a time, and the script filters on the status itself: Things refuses a `whose` filter on the status (-1700). The ids are read again at the end, and the list is read again when they changed. The result is a JSON object `{ projects: [...], todos: [...] }`.

**Project mapping.** Things projects (open) become non-archived remote projects. Completed and canceled projects become archived remote projects. Things areas are not surfaced as projects; their to-dos join a synthetic Inbox project. The synthetic Inbox project has the fixed id `"things-inbox"` and the name `"Inbox"`. It always appears first in the returned project list. To-dos with no project (inbox to-dos) and to-dos whose only container is a Things area are placed under the synthetic Inbox project.

**To-do mapping.** The `title` field maps to `title`, the `notes` field maps to `description`, and the `due_date` field maps to `due`. Completed and canceled to-dos are mapped with `done = true`. Checklist items (sub-tasks) are ignored; Things to-dos are always top-level (`parent = None`). Recurrence is not reported (`repeats = None`): JXA exposes no rule.

**Trashed to-dos.** `todo(id)` returns a `trashed: bool` field, set by scanning the Trash list's id array (`app.lists.byName("Trash").toDos.id().indexOf(id) !== -1`). `byId` builds a lazy specifier and never throws in JXA; only a property call contacts the app. When `trashed` is true the Extension returns `None`, treating the to-do as deleted.

**Writes.** Things has no idempotency key. Each write reads the current state of the to-do first. `complete`: skips the write when the to-do is already in the requested state. `change`: skips each field whose current value already matches the requested new value (`change.field.now`). `create`: uses a key-to-Things-id map in ExtensionStorage (ADR 0051) for idempotency. The map stores the last 200 entries (oldest pruned first). If the key was used before and the to-do still exists (not trashed, not deleted), it is returned without creating another. If the target project is not found, `create` returns `None` as the port requires. `delete`: moves the to-do to Things Trash; a NotFound result counts as deleted. Things also answers not found (-1728) for the delete of a to-do in the Logbook, so a completed to-do is reopened first.

**Moves.** JXA cannot send the Things `move` command (-1700), so the scripts run a fixed AppleScript handler for it and pass the id and the list name as parameters. A new to-do that cannot be placed is moved to the Trash before the error is returned.

**Errors.** The text of an osascript error is in the language of the system, so not found is recognised by its number, -1728.

**Custody Boundary.** Things runs on this machine, so the Feature does not cross the boundary: the Features page says "Local only" and asks no confirmation when it is switched on. Things Cloud, when the user has it on, is the user's own sync between their devices.

**Declared capabilities (ADR 0050).** The Extension has no changes-since point (every read returns everything). It cannot give the reason for a removed item (it reports `Removal::Unknown` indirectly through the absent-item mechanism of `everything = true`). It does not report recurrence.

## Why

- JXA is the only stable, documented automation interface for Things 3 that supports both reads and writes.
- The SQLite database schema is undocumented and version-dependent; reading it would break silently on any Things 3 update.
- Things Cloud has no public API.
- Always returning everything is correct because Things has no change history. The core handles the removal of absent items when `everything = true`.
- One snapshot call instead of multiple calls per sync reduces osascript overhead and avoids reading the Logbook, which grows unbounded and is not needed.
- `no_credential: true` avoids a startup write of a fake token and keeps the core's token check meaningful for other extensions.
- The key-to-id map for `create` is bounded (200 entries) and stored only in extension storage, so it survives restarts without polluting the main store.

## Considered options

- **Read the SQLite database directly.** Rejected. The schema is undocumented and may change with any Things 3 update.
- **Use the Things URL scheme.** Rejected. It is write-only; reads are not possible through it.
- **Use the Things Cloud API.** Rejected. No public API exists for Things Cloud.
- **Return `everything = false` with a fake point.** Rejected. Things has no change history, so a fake point would cause the core to miss removed items.
- **Store a fake TOKEN_KEY at startup.** Rejected. It writes a fake value to storage on every startup, is not meaningful as a credential check, and is misleading when the core logs token-related events.
- **Deduplicate `create` by title.** Rejected. Title is not unique. An id map keyed on the port's idempotency key is both correct and bounded.

## Consequences

- The Extension only runs on macOS. The binary compiles on all platforms; other platforms receive an error on the first call.
- Every Sync reads all open to-dos in all kept projects in one osascript call. For large Things libraries the read is slower than a change-based read.
- Create retries within the same 200-key window are idempotent. Retries that exceed the window (more than 200 distinct keys) may produce a second to-do.
- The scripts were run against Things 3.26 on a Mac set to Dutch. The tests use a fake runner, so a new Things version needs that check again.
