# The user can connect Gmail with an app password over IMAP

Amends ADR 0022, ADR 0051 and ADR 0088.
Amended by ADR 0096: for a mail account the user added, the program reaches the IMAP server of that account.
Amended by ADR 0101: such an account can also be at Gmail.

## Context

- The Google sign-in of ADR 0088 needs a Google Cloud project of the user, with a consent screen and an OAuth client.
- Google gives an app password in a few clicks to an account with 2-Step Verification. It works over IMAP and SMTP.
- ADR 0022 rejected an app password because it cannot be limited to reading.
- The sign-in now asks for `gmail.modify`, which also allows sending. The tool allow-list of the Connector and the
  Approval are the controls against sending in both ways.
- Gmail's IMAP server has extensions for the search syntax (`X-GM-RAW`), the message and thread ids (`X-GM-MSGID`,
  `X-GM-THRID`) and the labels (`X-GM-LABELS`) of Gmail. The ids are the ones of the Gmail API, in decimal.

## Decision

The user can connect Gmail with their address and an app password, next to the Google sign-in. One of the two is in use.

The same `connector-gmail` program serves the same nine tools. With an app password in its environment it speaks IMAP to
`imap.gmail.com` on port 993 over TLS, with the certificate checked. It reaches no other IMAP server, and it does not
use SMTP. The commands it can send are a closed list in code. The list has no command that deletes, purges, stores or
sends a mail. It reads with the folder open read-only. Its writes are: labels, the flags for the star and for read, the
label "Assistant", and a move into Spam or from Spam to the inbox.

The address and the password are in the secret storage of the Feature (ADR 0051), in the encrypted database (ADR 0030).
No route returns them, and no log or error text holds them. The backend gives them to the Connector process only. The
page says so when the database is not encrypted. An app password in the environment of the backend is not used.

The backend has the Connector log in once before it keeps a password. It refuses a text that is not 16 letters, so the
password of the Google account is not kept by mistake.

The credentials of the two ways do not mix. A stored app password removes the stored client and token, and a new client
removes the address and the password. A client in the environment wins. The Connector does not start with both.

A refused login is shown and repaired as a refused token is (ADR 0088). A new app password works without a restart.

## Why

- Setup takes a few minutes and no Google Cloud project.
- The tools, the ids and the search syntax stay the same. The rest of the assistant does not know which way is in use.
- The Connector stays the control over what is done with the mailbox, as it is with `gmail.modify`.

## Considered options

- **Other mail providers over IMAP.** Not part of this decision. They have no Gmail ids, search syntax or labels.
- **An IMAP library.** Rejected. A library offers the commands that this Connector must not have. The Connector uses ten
  commands, and a closed list of them is what limits it.
- **The password in the macOS Keychain.** Rejected, as in ADR 0051. The backend also runs where there is no Keychain.
- **The password in `.env`.** Rejected. The file is plain text in the checkout.

## Consequences

- **An app password gives full access.** Whoever gets it can read, send and delete all mail of the user, from anywhere,
  until the user removes it at Google. With the Google sign-in this is also true for reading and sending. The page
  says it next to the field.
- Google does not give app passwords to accounts with Advanced Protection and to some work and school accounts. Google
  ends them when the account password changes.
- A search lists mail by when it came into All Mail, not by its date. An imported mail can be in another place than with
  the Gmail API. `in:anywhere` does not include Spam and Trash; `in:spam` and `in:trash` read those folders.
- The user can hide a folder from IMAP in Gmail's settings. All Mail must be shown; the login check says so.
- A change of labels takes more than one command. A failure can leave a part of it, and is not reported as "nothing
  changed".
- The Connector reads the first 2 MB of a mail. Text after larger attachments is missing.
- The Connector gets a mail parser (`mail-parser`) and uses the TLS library that its HTTP client already brings.
