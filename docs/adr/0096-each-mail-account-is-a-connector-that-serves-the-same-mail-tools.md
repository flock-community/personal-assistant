# Each mail account is a Connector that serves the same mail tools

Amends ADR 0022, ADR 0034, ADR 0046, ADR 0066 and ADR 0089.
Amended by ADR 0101: an account can also be at Gmail's server, with an app password.

Open: the user asked for mail that an Extension delivers, as for Tasks and Calendars. This decision makes a mail account
a Connector and not an Extension. The user has not confirmed that yet.

## Context

- The user has more than one mailbox and wants them in the assistant at the same time. One of them is not at Gmail.
- Until now every mail path names the one Connector `gmail`.
- Tasks and Calendars have a contract for one kind of data, an Extension that implements it, and a local copy that a
  Sync keeps in agreement (ADR 0046, ADR 0047, ADR 0077). Mail has no local copy: the Mail tab and the model read the
  mailbox when they need it (ADR 0034).
- The model calls the mail tools itself, with an Approval and a Disclosure for each call, through one port (ADR 0020).
  An Extension is not a tool the model calls.
- Many mail services offer IMAP with a password: Fastmail, iCloud, GMX, mailbox.org and others. Microsoft takes only its
  own OAuth sign-in for Outlook.com and Microsoft 365.
- A plain IMAP server has none of Gmail's extensions: no Gmail search syntax, no id that stays the same when a mail
  moves to another folder, and no Gmail labels. `MOVE` and the marks for the archive and junk folders are optional.
- A sender can write any header, also an `Authentication-Results` header that names `mx.google.com`. RFC 8601 lets a
  reader trust such a header only from a server it knows.

## Decision

Each mail account is a Connector of its own. Gmail stays `gmail`. Every other account is `mail-<name>`. Each one serves
the mail tools below. The first service next to Gmail is any IMAP server that takes a password.

### The contract of a mail account

The contract is a set of tool names with their arguments and answers, as JSON text over the port for Connectors. What an
account can do is the set of tools its Connector declares. One function in the core, `is_mail_account`, decides whether
a Connector is a mail account.

| Tool | Arguments | Answer |
| --- | --- | --- |
| `search_messages`, required | `query`, `max_results` (1 to 25), `page_token` | Mails with `id`, `thread_id`, `from`, `subject`, `date` and `snippet`. Without `page_token` a list. With it, also an empty one, an object with `messages` and `next_page_token` |
| `get_message`, required | `id` | The same without `snippet`, and `to`, `body` (plain text), `truncated`, `authentication_results`, `unsubscribe_link`, `in_inbox`, `archived` and `in_spam` |
| `list_labels` | none | Labels with `id`, `name` and `type` |
| `modify_labels` | `message_id`, `add`, `remove` | The changed labels |
| `label_assistant` | `message_id` | The changed labels |
| `archive_message`, `unarchive_message` | `message_id` | `id` and `in_inbox` |
| `report_spam`, `unreport_spam` | `message_id` | `id` and `in_spam` |

The client shows the label folders only for an account with `list_labels`, Archive only for one with `archive_message`,
and Report spam only for one with `report_spam`. An IMAP account declares the two required tools and the last four.

The core knows an error only by its fixed text:

- The texts for a search the account does not do. The Mail tab shows them and the model gets them. One lists the terms
  that work, one says that a search for words took too long, and one for each folder of `in:` says that the account does
  not have it.
- The text for a refused password. After an act too it means that nothing was changed.
- "That mail is not in this mail account any more." The core treats the mail as not there.
- A list of texts for an act that changed nothing. The user is told that nothing was changed.

Every other text becomes a general error, because it can hold what the server said. After an act, a general error can
mean that the change was made.

### Names, ids and routing

The user gives an account a short name of 1 to 12 lowercase letters or digits. The Approvals, the Disclosures and the
Blocked Calls name the Connector `mail-<name>`. The name of a removed account is not used again.

The id of a mail names its account: `mail-<name>_<rest>`. The core takes the text before the first `_` of an id that
starts with `mail-`. Every other id is Gmail's. A read, an act, a stored summary, a draft and a link all go by the id.
An id of an account that is not there is unavailable and reaches no Connector. The program also refuses an id that names
another account.

### The identity of an IMAP mail

The `<rest>` of an id is `<seconds>-<hash>`. The seconds are the time at which the server received the mail
(INTERNALDATE), in hexadecimal. The hash is 128 bits of SHA-256 over the headers `Received`, `Message-ID`, `From`,
`Subject` and `Date`. The receiving server writes the time and the top `Received` header. A sender who copies the other
headers of a mail therefore makes a mail with another id.

There is no table of ids. To find a mail, the program searches the folders in a fixed order (inbox, archive, junk, sent,
drafts, trash, all mail) for the mails received from one day before to one day after, and compares time and hash. When
several mails are the same in both, the lowest UID in the first folder counts. The id stays the same after a move
between folders and after a restart. The limits are:

- A server that sets a new INTERNALDATE when it moves a mail makes the old id find nothing after an archive.
- At most 5000 mails of those days are read in one folder. A mail after them is not found.
- Opening a mail costs at least one search in each folder up to the one that holds it.

The thread id is a hash of the first id in `References`, else `In-Reply-To`, else the mail's own `Message-ID`.

### The sender check

`authentication_results` is always empty for an IMAP account. No mail there shows a passed sender check, and none is
matched to a Relation by its address. `unsubscribe_link` is always null.

ADR 0066 withholds "always" when the sender check failed. A check that was not made did not fail, so "always" for
Archive is offered on an IMAP mail that the stored verdict does not flag. This is a known difference from Gmail, where a
forged sender can fail the check. It is the same as for a Gmail mail without a check result.

### What the model and the buttons can do

The model is offered the two Lookups of an IMAP account, each under an Approval for that account. The four Outward Acts
are for buttons only: the model is not offered them, and a call it makes is a Blocked Call. An Approval holds for one
account. An "always" for one account never covers another.

Archive, Move to inbox, Report spam and Not spam each move one mail with the IMAP command `MOVE`. The archive and junk
folders are the ones with the marks `\Archive` and `\Junk`, else a folder with a common name, such as "Archive", "Spam"
or "Junk E-mail", also directly under the inbox. When the list of folders has no marks and the server can give them on
request (`SPECIAL-USE` and `LIST-EXTENDED`), the program asks for them. The act is refused, with nothing changed, when
the folder is missing, when the server does not announce `MOVE` after the login, or when the mail is in a folder the act
does not start from. The program creates no folder, and it does not copy and delete in place of a move.

### Search

An IMAP account takes a part of Gmail's search words: words, a "phrase", `from:`, `to:`, `subject:`, `is:unread`,
`is:read`, `newer_than:7d`, `older_than:7d`, `OR` between two terms, and `in:` with `inbox`, `sent`, `archive`, `spam`
or `trash`. `me` stands for the address of the account. Without `in:` a search looks in the inbox, the archive and the
sent mail, and skips the ones the account does not have. With `in:` for a folder the account does not have, the search
is refused with a text that names the folder. A query with any other term is refused whole. Text from a query is sent as
a quoted text or a literal and never as a command.

### The program

The same `connector-gmail` program serves an IMAP account in a third mode, in one process for each account. The mode has
its own variables: `MAIL_ACCOUNT`, `MAIL_ADDRESS`, `MAIL_PASSWORD` and `MAIL_IMAP_HOST`. The process gets these, a
minimal `PATH` and nothing of Gmail or another account. The program refuses to start when Gmail credentials are next to
them.

It connects to the one server the user named, on port 993 over TLS with the certificate checked. The server is a DNS
name with a dot. It sends the password only when the server announces `AUTH=PLAIN`, and only after the server asks for
it, because not every server takes it on the line of the command (`SASL-IR`). For another server the login says that the
server does not take a password. An IP address, a port and Gmail's own server are refused. The closed list of commands
of ADR 0089 holds for this mode too: it has no command to delete, purge, store or send a mail.

### Adding, changing and removing an account

The Feature "Other mail accounts" on the Features page holds the accounts, in its secret storage (ADR 0051).

- **Add.** The user enters a name, an address, a server and a password. The program logs in once, and the backend keeps
  the account only when the server took the login. The account is used from the next start of the backend.
- **Change the password.** The user saves the same name, address and server with a new password. The new password is
  tried first and then takes the place of the old one, without a restart. Summaries, drafts and Approvals stay. When
  the server no longer takes the stored password, the Mail tab and the Features page say so.
- **Switch.** One switch turns all these accounts off and on, at once.
- **Remove.** It works at once: a call under way ends and the process stops. The password, the "always" Approvals of the
  account, and the summaries, verdicts and drafts of its mail are deleted. The Sessions and the Disclosures stay, and so
  does the mail at the service. The name is kept, so that no later account gets it. It is stored before anything is
  deleted: an account whose removal did not finish is not used again, also after a restart, and the user removes it
  again. A summary, verdict, proposal or "always" that is ready only after the account went out of use is not stored.

### The questions of the request

- **Which service first?** Any IMAP server with a password. One implementation serves many services.
- **One inbox or a list for each account?** The Mail tab shows one list for each account, with a switch between them
  when there are two or more. There is no combined inbox. The Draft replies folder holds the drafts of all accounts. For
  each page of it, an IMAP account that does not answer is asked once.
- **What must every service support?** Search and read. The rest is shown when the account declares it.
- **A local copy?** No. A mail is read when it is needed, as in ADR 0034.
- **Can the user choose for each account whether the assistant reads it?** Not yet. The assistant reads an IMAP mail
  only when the user opens it, asks Mail assist about it, or approves a Lookup. All background reading is Gmail only.
- **An Approval for each account or for all?** For each account.
- **Wait for an interface for outside Extensions?** No. The contract is the set of tools above.

## Why

- Approvals, Disclosures and Blocked Calls are kept by Connector name. A Connector for each account makes them hold for
  one account, with no new rule.
- The model and the Mail tab use the same tools for every account, so there is one description of what mail can do.
- An Extension delivers items for a local copy and is not called by the model. Mail has no local copy and the model
  calls its tools.
- An id that names its account works in every stored table, route and link with no migration.
- A name that is never used again keeps an old Approval, Disclosure or mail id from pointing at another mailbox.
- The behaviour of `MOVE` on a server we do not know is left to a button the user presses, and not to the model. Two
  tools for each account also keep the list of tools short.
- One program keeps one closed list of IMAP commands and one binary to install.

## Considered options

- **A typed contract for mail, implemented by a mail Extension.** Rejected. It would read the JSON of the Connector into
  types and write it again for the model, and nothing would use the types in between.
- **Microsoft first.** Rejected. It needs a second OAuth sign-in and an app registration by the user.
- **One combined inbox.** Rejected. It needs a merge over the page tokens of several servers.
- **One Connector for all accounts, with the account as an argument.** Rejected. An Approval for the Connector would
  cover every account.
- **A local copy of the mail.** Rejected. It needs a Sync and stores whole mailboxes, and no part of the request needs
  it.
- **A separate program for IMAP accounts.** Rejected. It would hold a second list of commands, and the install would
  build and find a second binary.

## Consequences

- **This amends ADR 0022.** The bundled mail program also serves accounts that are not Gmail.
- **This amends ADR 0034.** The Mail tab reads each account through its own Connector.
- **This amends ADR 0046.** Mail does not get an Extension contract. The contract of mail is the set of tools above.
- **This amends ADR 0066.** The button acts work for each mail account that declares them. For an IMAP account the
  sender check never takes "always" away.
- **This amends ADR 0089.** The program reaches another IMAP server than `imap.gmail.com` when the user added an account
  there.
- **A mail password often gives full access.** Whoever has it can read, send and delete all mail of the account. It can
  be the password of the account itself, where a service has no app passwords. It is in the database, encrypted when the
  database is, and in the environment of the process of that account.
- An account that was added needs a restart of the backend. A removal does not.
- Without background reading, the Mail assist prefetch, the Mail Inbox Run, the mail source of a Round and the mail
  trigger of a Scheduled Task do nothing for an IMAP account.
- A second Gmail account is not possible. Microsoft accounts are not possible. An IMAP account has no labels.
- The address or the server of an account cannot be changed. The user removes the account and adds it under another
  name.
- The terminal client shows Gmail only. It has no switch between accounts.
- Verified against Dovecot 2.3.21 in Docker, over loopback and without TLS: list, open, page, move, report spam, undo,
  search, text that is not ASCII, and a server that announces `MOVE` only after the login.
- On 2026-12-30 sixteen public servers were asked `CAPABILITY` without a login, over TLS with the certificate checked.
  All answered. Two of them, Strato and Ziggo, do not announce `SASL-IR`. outlook.office365.com announces
  `LOGINDISABLED` and only `XOAUTH2`, which confirms that Microsoft needs OAuth. No account was used.
- Not verified: a login, reading and the acts at a public mail provider, and whether other servers keep INTERNALDATE on
  a `MOVE`.
- We open this decision again when the user wants background reading for these accounts, when a mail service cannot
  serve the two required tools, or when mail gets a local copy.
