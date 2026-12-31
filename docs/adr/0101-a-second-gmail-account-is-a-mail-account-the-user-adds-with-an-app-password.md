# A second Gmail account is a mail account the user adds with an app password

Amends ADR 0089 and ADR 0096.

## Context

- ADR 0096 refuses Gmail's own server for a mail account. A second Gmail account was not possible.
- The way of ADR 0096 for any IMAP server does not fit Gmail. Gmail has no folder with the mark `\Archive`, so Archive
  would be refused.
- The program has a way for Gmail over IMAP with an app password (ADR 0089). It uses Gmail's search syntax, ids and
  labels.
- The background passes and the labels name the one Connector `gmail`.

## Decision

The user adds a second Gmail account under "Other mail accounts", with the server `imap.gmail.com` and an app password.
It is a Connector `mail-<name>`, as each account of ADR 0096.

For this server the program uses the way of ADR 0089. `imap.googlemail.com` is the same server. The id of a mail is
`mail-<name>_` and Gmail's id, in hexadecimal. An account has the two Lookups and the four acts of ADR 0096, and no tool
for labels.

- **Search** takes the whole Gmail search syntax. Without `in:` it looks in All Mail.
- **Archive** removes the label Inbox. **Report spam** moves the mail to Spam.
- **The login** also checks that Gmail shows All Mail over IMAP. Spaces in the app password are removed, because Google
  shows it in groups of 4 letters.
- **The sender check and the unsubscribe link** are left out, as for each added account.

## Why

- The names, ids, Approvals and removal of ADR 0096 hold with no new rule and no migration.
- Both ways are in the program already. The new part gives the ids the name of the account.

## Considered options

- **The way for any IMAP server, with All Mail as the archive folder.** Rejected. It needs an exception for Gmail in the
  search and in each move, and has ids of its own where Gmail gives fixed ones.
- **A second account under the Feature Gmail.** Rejected for now. The labels, the Mail Inbox Run, the prefetch and the
  scheduled tasks name one Connector, so each of them would need a choice of account.
- **The Google sign-in for a second account.** Rejected for now. The sign-in of ADR 0088 holds one account.

## Consequences

- **This amends ADR 0096.** Gmail's server is accepted for a mail account.
- **This amends ADR 0089.** The program can reach `imap.gmail.com` for more than one account, in one process for each.
- A second Gmail account has no background reading, no label folders and no sender check. The Mail tab says for its mail
  that the sender check is not done.
- The search tool tells the model the search words of ADR 0096, which all work at Gmail. It does not name the others.
- The assistant does not refuse an account that is also connected under the Feature Gmail. The user then sees its mail
  twice.
- Not verified: a login at the real Gmail.
- We open this decision again when the user wants labels or background reading for a second Gmail account.
