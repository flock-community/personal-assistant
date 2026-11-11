# The Mail tab reads Gmail through the Connector for the user

## Context

- The Gmail Connector (ADR 0022) is a local MCP program. It alone holds the Gmail credentials.
- Until now only the model called it, behind an Approval and a Disclosure (ADR 0020).
- The user wants to read the mailbox in the client without asking the assistant.
- A read the user starts sends nothing to the model. The search words go from the user to their own mailbox.

## Decision

The backend has a Mail service that calls the three Lookups of the Gmail Connector: `search_messages`, `get_message` and `list_labels`. It serves them to the client as `GET /mail`, `GET /mail/{id}` and `GET /mail/labels`. The client shows them in a Mail tab with folders, a list and a reading pane. The tab is read-only. The service writes no Approval and no Disclosure. It does not call `modify_labels`.

## Why

- The credentials stay in the Connector process. The backend has no second Gmail client.
- The Connector's tool list stays the limit on what the backend can do to the mailbox.
- The Custody Boundary is not crossed: the mail goes to the user's own screen.

## Considered options

- **A second Gmail client in the backend.** Rejected. It needs the credentials in the backend process.
- **Route the reads through the Approval flow.** Rejected. The user is the caller, so there is nobody to ask.

## Consequences

- When the Connector is off, the endpoints answer `configured: false` with empty lists and the tab says Gmail is not connected.
- A failed read answers 424 `mail-unavailable`. The client does not take it for an unreachable backend.
- A mail the user reads is not in Recall. Only what the user says about it in a Message enters Recall.
- Labelling, archiving and replying from the tab need a new decision: they are Outward Acts.
