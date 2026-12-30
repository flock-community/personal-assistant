# The Mail tab reads Gmail through the Connector for the user

Amended by ADR 0038: the tab is no longer read-only; mail-assist results are stored and mail reaches the local model. Amended by ADR 0058: the user can attach a mail to a new Session. Amended by ADR 0066: the user archives a mail and moves it back to the inbox from the tab, after an Approval. Amended by ADR 0081: the stored summary of a mail can go into a Vault note, on the user's Approval of the exact text. Amended by ADR 0096: the tab reads each mail account through its own Connector, with a switch between them.

## Context

- The Gmail Connector (ADR 0022) is a local MCP program. It alone holds the Gmail credentials.
- Until now only the model called it, behind an Approval and a Disclosure (ADR 0020).
- The user wants to read the mailbox in the client without asking the assistant.
- A read the user starts sends nothing to the model. The search words go from the user to their own mailbox.

## Decision

The backend has a Mail service that calls the three Lookups of the Gmail Connector: `search_messages`, `get_message` and `list_labels`. It serves them to the client as `GET /mail`, `GET /mail/{id}` and `GET /mail/labels`. One search reads at most the 200 most recent mails, in pages of 25, whatever its query or label filter is. The client shows them in a Mail tab with folders, a list and a reading pane. The tab is read-only. The service writes no Approval and no Disclosure. It does not call `modify_labels`.

## Why

- Each hit costs the Connector one request to Gmail. A page of 25 stays inside the backend's 30 second limit for a Connector call. The cap of 200 bounds the work and the data one search moves.
- The credentials stay in the Connector process. The backend has no second Gmail client.
- The Connector's tool list stays the limit on what the backend can do to the mailbox.
- The Custody Boundary is not crossed: the mail goes to the user's own screen.

## Considered options

- **A second Gmail client in the backend.** Rejected. It needs the credentials in the backend process.
- **Route the reads through the Approval flow.** Rejected. The user is the caller, so there is nobody to ask.

## Consequences

- **The page token.** `search_messages` takes an optional `page_token`. With it, the answer is an object with `messages` and `next_page_token`. Without it, the answer is the bare list, as before. The model's tool schema does not list `page_token`, so the model does not use it. The Connector still has four tools and sends only GET requests and the one label POST.
- **The cap.** The `next` value the backend gives the client holds the count of mails read so far and the Gmail token. The Mail service stops at 200 and answers `capped: true` when the search had more. The count is not signed. A client that changes it reads its own mailbox in another order, nothing more.
- **The client.** The tab loads one page at a time with a Load more button and shows "Showing the 200 most recent mails" when capped.

- When the Connector is off, the endpoints answer `configured: false` with empty lists and the tab says Gmail is not connected.
- A failed read answers 424 `mail-unavailable`. The client does not take it for an unreachable backend.
- A mail the user reads is not in Recall. Only what the user says about it in a Message enters Recall.
- Labelling, archiving and replying from the tab need a new decision: they are Outward Acts.

## Amendment: a mail goes into a Session on request (ADR 0058)

The user can send one mail from the tab into a new Session with "Discuss in chat". The model then reads that mail, and
the saved draft, in the Session. A mail the user only reads in the tab still goes to no Session.
