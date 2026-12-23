# The user connects Gmail on the Features page and the backend stores the credentials

Amends ADR 0022, ADR 0051 and ADR 0069.
Amended by ADR 0089: an app password over IMAP is a second way to connect.

## Context

- To set up Gmail, the user puts a client id and secret in `.env`, runs `make gmail-consent`, copies the printed
  refresh token into `.env`, turns Gmail on and restarts the backend (ADR 0022).
- `.env` is a plain file in the checkout.
- Google ends a refresh token after 7 days while the user's Google Cloud app is in "Testing". It can also end one at
  another time. The assistant showed no reason: mail calls failed.
- The database is encrypted (ADR 0030), and each Feature has secret storage in it (ADR 0051).
- ADR 0069 names the secrets of Gmail on the Features page as the next step.

## Decision

The user pastes the JSON file of their Google "Desktop app" client on the Features page and presses Connect Gmail. The
backend starts the `connector-gmail` program with the argument `consent`. The program runs the consent flow of ADR 0022
(PKCE, a loopback redirect, 5 minutes) and writes the address of Google's page, then the refresh token, to its stdout.
The page shows the address as a link. The backend keeps the client id, the client secret and the refresh token in the
storage of the Feature.

A client id and secret in the environment win over the stored ones. A refresh token goes only with the client it was
given for: one in the environment without a client there is not used. When the refresh token comes from the environment,
the page offers no sign-in.

When Gmail is on and a credential is missing, the backend starts with Gmail off, also when the configuration turned it on.
The user can then connect it on the page.

When Google answers `invalid_grant`, the Connector reports it with a fixed text. The Features page then says that Google
no longer accepts the sign-in. A new sign-in gives the token to the running Connector at its next call, with no restart
of the backend. The switch of Gmail still applies at the next start.

The client cannot be replaced or removed while Gmail is on and connected. A new client removes the stored token. Forget setup switches
Gmail off, removes the three values and takes them from the running Connector.

A field of a Feature can be a link: an https address the client opens.

## Why

- The user edits no file and copies no token.
- The credentials get the encryption of the database.
- The Connector program stays the only one that reaches Google. The backend reads two lines from it.
- The user sees why mail stopped and repairs it in the same place.

## Considered options

- **Our own verified Google client.** Rejected. More than 100 users need Google's review and a paid security assessment
  each year.
- **A hosted service that holds the sign-in.** Rejected. Mail and tokens pass through a third party.
- **IMAP with an app password.** Not part of this decision; see ADR 0089.
- **The backend runs the consent flow itself.** Rejected. The backend would reach Google's token endpoint, and the
  Egress Allowlist (ADR 0031) would need it.
- **Start and stop Gmail live with its switch.** Rejected for now. The services take their Connectors at start. The first
  setup needs one restart.

## Consequences

- `make gmail-consent` and the environment variables stay. A user who has them sees no change.
- The redirect goes to the machine the browser runs on. The user opens the link on the computer that runs the backend.
- With `PA_DB_ENCRYPTION=off` the credentials are plain text in the database file.
- The server has no authentication. A local program that reaches the API can start a sign-in, or replace the client while
  Gmail is off, as in ADR 0051. No route returns a credential. The link holds the client id, a one-time state and a PKCE
  challenge.
- Forget setup does not withdraw the access at Google. The page says where the user does that.
- The refusal is known only after a mail call. The backend does not check the token by itself.
