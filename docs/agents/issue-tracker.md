# Issue tracker: Linear

Issues and specs for this repo live in Linear, in the **Personal Assistant** team (key `PER`,
workspace `flock-personal-assistant`). Use the `linear-server` MCP tools when they are connected. The GitHub
repo's Issues are not used.

## Without the MCP tools: the `linear` CLI

In a cloud session the MCP server can fail to connect. The `linear` CLI then works with the `LINEAR_API_KEY` in the
environment. Do not ask the user to reconnect first.

- **Read**: `linear issue view PER-124` (title, state, description, comments).
- **List / query**: `linear issue query --help` for filters.
- **Create / update / comment**: `linear issue create`, `linear issue update PER-124`, `linear issue comment add`.
- **Anything else**: `linear api '<GraphQL query>'`, for example
  `linear api '{ issue(id: "PER-124") { title state { name } children { nodes { identifier title } } } }'`.

The conventions below name the MCP tools; the CLI and GraphQL equivalents take the same fields.

## Conventions

- **Create an issue**: `save_issue` with `team: "Personal Assistant"` and a `title`. Omit `id` when creating.
- **Update an issue**: `save_issue` with `id` set to the identifier (e.g. `PER-12`). Prefer `patch`
  over resending the whole `description`.
- **Read an issue**: `get_issue`. **List**: `list_issues` with `team`, `label`, `state`, `parentId` filters.
- **Comment**: `save_comment`. **List comments**: `list_comments`.
- **Labels**: `addLabels` / `removeLabels` on `save_issue`; `list_issue_labels` to see what exists.
- **Close**: `save_issue` with `state: "Done"` (or `"Canceled"` where that is the honest outcome).

Pass markdown with real newlines, not escape sequences.

## When a skill says "publish to the issue tracker"

Create a Linear issue in the `Personal Assistant` team.

## When a skill says "fetch the relevant ticket"

Call `get_issue` with the identifier, and `list_comments` for its discussion.

## Wayfinding operations

Used by `/wayfinder`. The **map** is a single issue whose **sub-issues** are its tickets.

- **Map**: an issue labelled `wayfinder:map`, holding the Destination / Notes / Decisions-so-far /
  Not-yet-specified / Out-of-scope body.
- **Child ticket**: an issue created with `parentId` set to the map's identifier — Linear's native
  parent/sub-issue relationship. Labels: `wayfinder:<type>` (`research` / `prototype` / `grilling` / `task`).
- **Blocking**: Linear's native `blockedBy` / `blocks` issue relations, set via `save_issue`. These
  render in Linear's own UI, so the frontier is visible without opening the map. Remove with
  `removeBlockedBy`. A ticket is unblocked when every blocker is in a completed or cancelled state.
- **Frontier query**: `list_issues` with `parentId: "<map>"` and `state: "backlog"` (or any
  non-completed state), then drop any ticket with an unresolved blocker or an assignee.
  First in map order wins.
- **Claim**: `save_issue` with `assignee: "me"` — the session's first write.
- **Resolve**: `save_comment` with the answer, then `save_issue` with `state: "Done"`, then append a
  context pointer (gist + link) to the map's Decisions-so-far via a `patch`.

## Labels

`wayfinder:map`, `wayfinder:research`, `wayfinder:prototype`, `wayfinder:grilling`, `wayfinder:task`
exist as team labels on `Personal Assistant`.
