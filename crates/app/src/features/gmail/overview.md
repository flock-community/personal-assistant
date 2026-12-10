Gmail reads your mailbox, read-only. The Mail tab lists your inbox and opens a mail, and in a conversation the assistant can look a mail up when you ask. Every lookup in a conversation asks for an Approval first, and each call is kept as a Disclosure.

It cannot send, delete or change a mail.

Gmail needs a client id, a client secret and a refresh token of your own Google project, in the environment of the backend. It starts with the backend, so turning it on or off applies at the next start.

To set it up: put the client id and secret of a "Desktop app" OAuth client in `.env`, run `make gmail-consent` to grant access, add the `GMAIL_REFRESH_TOKEN` it prints to `.env`, turn Gmail on here, and restart the backend.
