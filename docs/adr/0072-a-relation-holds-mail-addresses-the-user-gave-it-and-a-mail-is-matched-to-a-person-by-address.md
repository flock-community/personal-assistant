# A Relation holds mail addresses the user gave it, and a mail is matched to a person by address

Amends ADR 0032 (a Relation is no longer a name only) and ADR 0033 (erase and the People page). Adds to ADR 0034: the
Mail tab writes one local row on the user's press.

## Context

- The user reads a mail in the Mail tab and wants the Notebook pages about its sender and its topic. From a person and
  from a Thread page the user wants that person's or that topic's mail.
- A Relation is a name the user said in a Message (ADR 0032). Only the user links two names. The assistant never
  proposes a link.
- The display name in a `From` header is written by the sender. Anyone can send a mail with the display name of a
  person the user knows.
- A Fact is what the user said (ADR 0032). Mail text never becomes a Fact (ADR 0034). Notebook pages are files in the
  Notebook folder (ADR 0025): text on a page leaves the encrypted database.
- The Mail tab searches Gmail with a query the user sees, and asks no Approval for it (ADR 0034).

## Decision

A Relation holds zero or more mail addresses, in lower case, in the table `relation_addresses`. One address belongs to
one Relation. Only the user adds an address: with a mail open ("Link the sender to a person", a list of the existing
Relations) or on the People page. The backend refuses an address that could change a Gmail search: only letters,
digits and `. _ % + -` before the `@`, a domain of letters, digits and hyphens with at least one dot, at most 254
characters.

With a mail open, the client shows at most five Notebook pages: first the page of the Relation that holds the sender's
address (linked Relations share it), then the Thread pages whose Facts match the subject and the first 500 characters of
the body, by keyword and by vector search merged by rank (ADR 0017). The display name never matches; it only orders the
list of people to link. The sender is matched to a person, and offered for linking, only when the
`Authentication-Results` header Gmail added (the topmost one, from `mx.google.com`) says `dmarc=pass` for the domain of
the sender's address, read by the parser of the mail check (ADR 0038). Otherwise the client shows no person and no "Link
the sender to a person"; the Thread pages still show. A mail whose `From` has an address that was not confirmed shows an
(i) that says so. A mail without a DMARC record for its domain (`dmarc=none`) never matches a person, also when the user
linked the address. If Gmail wrote no `Authentication-Results` header, a header the sender wrote that names
`mx.google.com` is read as Gmail's, as ADR 0038 accepts for the mail check. No chat model is called. The subject and the
body go to the local embedding model only and are not stored or logged. Without the embedding model the keyword search
runs alone.

On the People page, a Relation with an address has a link "Mail": the Mail tab opens on the Gmail search
`from:<a> OR to:<a>` for each address of the Relation and of the Relations linked to it. The search is Gmail's, so it
can list a mail with a forged `From` for the address; opening that mail shows no person, because the reading pane runs
the check. The list is not filtered: that would take one Gmail fetch per listed mail. An (i) next to "Mail" tells the
user. In the Notebook view, each Thread page has a line "Search mail for <title>" under its heading: the Mail tab opens
on the title as one quoted phrase, its own quotes removed. The backend builds both queries, and leaves the links out
when Gmail is not connected. The Thread line is in the Notebook view only: the page file does not change and the model
never sees the line. The backend sends the Thread page's query next to the page text, not in it, and the client draws
the line. A link in the page text, which the model wrote, opens in a new tab as before, so no text the model wrote opens
an address of the client in place.

An address is Personal Data. Erase of a Relation destroys its addresses in the same transaction, and the confirmation
names them. Erase Everything empties the table. Rename keeps the addresses. The Audit Export lists the addresses on the
page of each Relation, also for a Relation with no Facts.

## Why

- A display name is written by the sender. A match on it lets a stranger attach a mail to a person.
- The `From` address is written by the sender too. A forged `From` must not show a known person's name and page, or
  let the user link a stranger's mail to that person. DMARC pass is the check Gmail already ran that ties the `From`
  domain to the sending server; a header further down came with the mail and is not read.
- An address the user gave is the user's own statement about the person, and the primary key makes "one Relation per
  address" a rule of the store.
- An address is not something the user said in a Message. As a Fact it would enter Recall, prompts and Notebook files.
- A link to a Gmail search shows the user what is sent before it is sent, and stores nothing.

## Considered options

- **The address as a Fact.** Rejected. A Fact enters Recall and the prompts, and a Notebook page shows it in a plain
  file.
- **Addresses collected or proposed by the assistant.** Rejected. Only the user links a name to a person (ADR 0032,
  ADR 0033).
- **A match on the display name.** Rejected. The sender writes it.
- **A match on the `From` address alone.** Rejected. Anyone can write it; a forged mail would show the person's page.
- **A stored index of the mail of each person.** Rejected. It keeps mail ids and mail text in the database, and the
  Mail tab already searches Gmail on demand.
- **An endpoint that returns the related mail of a page.** Rejected. A link to the Mail tab with a query shows the
  search and uses the list, paging and cache the Mail tab has.

## Consequences

- A Relation's address reaches Gmail only as a search the user starts with "Mail". A Thread's title reaches Gmail only
  when the user presses "Search mail for <title>". Neither asks an Approval or writes a Disclosure, as for a search the
  user types (ADR 0034).
- The address is the first datum on a Relation that the user did not say in a Message. A later change that puts it in a
  prompt, in Recall or on a Notebook page breaks this decision; a test searches turns, page prompts and Notebook files
  for an address.
- Suppress has no code yet. When it is built, a suppressed Relation must not match a mail.
- We open this decision again when the user wants addresses found from mail, or another mail provider than Gmail.
