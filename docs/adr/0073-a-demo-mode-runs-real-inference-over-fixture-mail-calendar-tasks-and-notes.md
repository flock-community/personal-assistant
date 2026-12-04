# A demo mode runs real inference over fixture mail, calendar, tasks and notes

## Context

- The assistant is shown to other people. A demo with the user's own mail, calendar, tasks and notes shows Personal
  Data. A demo with scripted model answers does not show what the assistant does.
- Gmail (ADR 0022), the calendar (ADR 0023) and Todoist (ADR 0046) are outside services that need credentials. The Vault
  (ADR 0037) and the Notebook (ADR 0025) are folders on this machine. The database holds the user's conversations and is
  encrypted (ADR 0030).
- Web search (ADR 0054) reads public pages and holds no Personal Data.
- Each outside service is reached through a port: `Connector`, `Calendar` and `TaskExtension`. The composition root
  chooses the adapter for each port at start.
- The model server that answers fastest can run on another machine than the browser that shows the demo.

## Decision

Demo mode is a switch that the backend reads at start: `demo.enabled` in the configuration, or `PA_DEMO=true`. In demo
mode the composition root puts demo adapters in place of Gmail, the calendar and the Todoist Extension. They answer
from the JSON files in `demo.fixtures` (`demo/` by default): `mail.json`, `calendar.json` and `tasks.json`. The model
server, the embedding model and web search are the real ones. The database (plain), the Notebook and the Vault are put in
`demo.folder` (`.demo/` by default), after the environment overrides, so no `PA_DB_PATH`, `NOTEBOOK_PATH` or
`PA_VAULT_PATH` reaches past them. On the first start the fixture Vault `demo/vault/` is copied there. The calendar
address and speech to text are switched off, and the Gmail credentials are not read.

The demo mailbox offers the tools of the Gmail adapter and answers in the shapes of the Gmail Connector: search with a
part of Gmail's syntax and pages, read, labels, archive and its undo. The demo task manager takes the place of Todoist,
under its id, with a token stored, so the user connects it on the Features page. It keeps creates, changes, completions
and deletes. Both keep their changes in memory until the backend stops. Calendar events and due days are relative to
today; mail times are relative to the start.

`make demo` runs the model server (or uses a running one), the backend in demo mode on port 8095 with
`demo/demo.toml`, and the client on 15173 against it, apart from the ports of `make dev` and of the user's own
assistant. Everything listens on loopback. From another device the user puts the client on the tailnet with
`tailscale serve` on a port of its own, or forwards it over SSH.

## Why

- A switch read at start never runs on the user's open database. A toggle in the client would switch a backend that
  holds the user's data.
- The demo adapters sit behind the same ports as the real ones, so every surface (Mail tab, mail assist, Rounds, the
  Agenda, Linked Tasks, Approvals) runs its real code over the fixture data.
- Fixture files in the repository change without a build, and a demo looks the same on any day.

## Considered options

- **A switch in the client's settings.** Rejected. It switches a running backend that has the user's database open.
- **A fake Gmail and Todoist HTTP server, with the real adapters.** Rejected. It needs another process and fake OAuth,
  and the Gmail Connector would still need credentials.
- **The test fakes in `pa-application::testing`.** Rejected. They answer fixed test data, and the application crate
  ships them only for tests.

## Consequences

- A change to the Gmail Connector's tools or answer shapes, or to the `TaskExtension` contract, also needs the demo
  adapters changed. The tool list is shared with the Gmail adapter.
- Changes to mail and to the demo task manager are lost at a restart. A Sync after a restart reads everything again.
  The database, the Notebook and the Vault copy keep theirs until `make demo-reset`.
- The Recall starts empty. A demo that needs Facts starts with a conversation.
- Voice notes and the microphone are off in demo mode.
