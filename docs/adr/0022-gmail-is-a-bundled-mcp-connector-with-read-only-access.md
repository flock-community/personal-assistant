# Gmail is a bundled MCP Connector, with read-only access first

Amended by ADR 0046: an Extension that we do not ship can be added.

Amended by ADR 0039: an Outward Act the user starts with a button offers "always".

Amended by ADR 0066: `archive_message` and `unarchive_message` remove and add INBOX; no other tool reaches it.

Amended by ADR 0075: `label_assistant` creates the label "Assistant" when it is missing and applies it to one message.
It is the one tool that creates a label, and the name is fixed in the Connector.

Amended by ADR 0089: the user can also connect with an app password over IMAP. The Connector has nine tools.

Amended by ADR 0094: the user can add MCP servers.

Amended by ADR 0088: the user connects Gmail on the Features page, and the credentials can be in the database.

Amended by ADR 0096: the same program also serves mail accounts at other IMAP servers, each as a Connector of its own.

## Context

- The first Connector is the user's Gmail account.
- Gmail access options for a personal account:
  - **The Gmail API with OAuth.** `gmail.readonly` is the narrowest scope that returns message bodies. Applying a
    label needs `gmail.modify`, and that scope also allows sending. A draft needs `gmail.compose`, which also allows
    sending. No scope allows labels or drafts without send.
  - **IMAP with an app password.** The password gives full access: read, send and delete. It cannot be limited.
- The user creates their own Google Cloud OAuth client. In the "Testing" status, refresh tokens expire after 7 days.
  An app in "In production" status that is not verified shows the user a warning once. Verification is not required
  for personal use with fewer than 100 users.
- Google's own Gmail MCP server is a preview, may not accept personal accounts, and asks for `gmail.compose` together
  with `gmail.readonly`.
- Community Gmail MCP servers store tokens in plain files in the home folder, and most of them expose send.
- The user wants an MCP client and Connectors that the app starts itself, with none exposed to outside clients.

## Decision

The Gmail Connector is an MCP server that we write in Kotlin and ship with the app. The backend starts it and talks to
it over stdio. The server calls the Gmail REST API. Its tools are an allow-list in code. The first slice asks for
`gmail.readonly` and has two tools: search and get message.

## Why

- We choose the scope, the tools and where the token is kept. A third-party server would hold a mailbox token next to
  send tools that we could only switch off by configuration.
- `gmail.readonly` cannot send. The first slice tests the port, the Approval and the Disclosure (ADR 0020) with a token
  that cannot do harm outside the mailbox.
- MCP keeps the boundary between the backend and a Connector the same for later Connectors.

## Considered options

- **A community Gmail MCP server, bundled.** Rejected. It holds the token in its own files, and it ships send tools.
- **Google's Gmail MCP server.** Rejected. It is a preview, and it asks for `gmail.compose`, which can send.
- **IMAP with an app password.** Rejected. The password cannot be limited to reading.
- **A Gmail adapter in the backend without MCP.** Rejected. Each later Connector would need its own adapter shape.

## Consequences

- **Labels are the next slice.** They need `gmail.modify`, which can also send. From that slice on, the Approval in
  ADR 0020 and the tool allow-list are the only controls against sending.
- **Only Connectors that we ship exist.** The user cannot add an MCP server. Open this again after Approval and
  Disclosure have been in use.
- **The token is in a `.env` file.** The client ID, the client secret and the refresh token are in a `.env` file that
  git ignores. A one-time script runs the consent flow and prints the token. The user copies it into `.env`. The
  backend only reads the file. The threat model lists this under "not yet claimed". It needs an update before any other
  user runs the assistant.
- **The OAuth client is "In production" and not verified,** so the refresh token does not expire after 7 days. Google
  does not state this for unverified apps. If tokens expire, the user runs the script again.
- **The egress test.** The Connector runs in its own process. Its test checks that it reaches only Google's Gmail and
  OAuth hosts. The backend's test checks that it reaches the Connector only through the port.
- **Reachability.** The backend listens on loopback only. A Gmail token makes this a precondition: the backend must
  not be reachable from another device except through the tailnet.

## Amendment: how the backend starts the Connector

The backend starts the Connector only when `connectors.gmail.enabled` is true. `application.yml` sets it to false (ADR
0021). `make dev` loads `.env` into the environment of the backend, and enables the Connector with
`--connectors.gmail.enabled=true` only when `GMAIL_REFRESH_TOKEN` is set there. `.env.example` lists the three names
without values.

The backend gives the child process only the three credentials, the two optional base URLs, a `JAVA_HOME` and a minimal
`PATH`. It does not pass its own environment on. When the Connector is enabled and a credential is blank, or the
installed Connector is missing, the backend does not start.

`connectors.gmail.command` is trusted local configuration: the backend runs the file it names, with the credentials in
its environment. Whoever can change `application.yml`, the start arguments or the environment of the backend can make it
run any program. This is the same trust as the `.env` file. The user starts the Connector setup with `make gmail-consent`.

## Note: labels shipped (PER-119)

The consent scope is now `https://www.googleapis.com/auth/gmail.modify`, replacing `gmail.readonly`. The Connector has
two new tools: `list_labels` (a Lookup) and `modify_labels` (the first Outward Act). `modify_labels` takes a message id
and up to 5 label names to add and up to 5 to remove. It applies only labels that already exist and resolves names
through `users.labels.list`. It allows user labels and the system labels STARRED, IMPORTANT and UNREAD. It refuses
every other system label, including TRASH, SPAM, INBOX, SENT, DRAFT, CHAT and the CATEGORY_* labels, so it cannot
archive or delete. A label that Gmail lists without a type is treated as a system label. It cannot create labels. Its one POST goes to
`users.messages.modify`.

`modify_labels` offers once, this Session and deny. It does not offer always (ADR 0020). While the model's Context holds
a Connector result, including the result of an earlier `modify_labels`, a standing SESSION Approval does not cover it
and the user is asked again.

The token now also allows sending and deleting. No tool does either, and the egress test limits the Connector to GET
requests and that one POST path. Nothing else stops a send if a tool were added, so the allow-list and the Approval are
the controls (threat model, Connector provider row).

Existing users must run `make gmail-consent` again and replace `GMAIL_REFRESH_TOKEN` in `.env`. A refresh token granted
for `gmail.readonly` does not allow the label calls: Gmail answers them with HTTP 403.

## Amendment: the Connector is a Rust program (ADR 0027)

The Connector is the `connector-gmail` binary of the Rust workspace (`crates/connector-gmail`), with the same four
tools, the same allow-list and the same two hosts. `cargo build` puts it next to the backend binary, where the backend
looks for it unless `connectors.gmail.command` names another program. The one-time consent is the `gmail-consent`
binary (`make gmail-consent`). The setting that turns the Connector on is `connectors.gmail.enabled` in `config.toml`
or `PA_GMAIL_ENABLED`; it stays false by default. The child process gets the three credentials, the two optional base
URLs and a minimal `PATH`. It no longer gets a `JAVA_HOME`.
