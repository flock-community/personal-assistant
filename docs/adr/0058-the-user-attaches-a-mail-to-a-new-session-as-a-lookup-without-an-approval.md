# The user attaches a mail to a new Session as a Lookup without an Approval

Amends ADR 0021, ADR 0034 (the Mail tab) and ADR 0038.

## Context

- The Mail tab (ADR 0034) shows a mail with its summary, its verdict and the user's draft reply (ADR 0038).
- The user wants to talk about one mail with the assistant: ask about it, and have a reply written over several turns.
- In a chat turn, the model reads a mail with the Gmail Lookup `get_message`. The Lookup needs an Approval and leaves a
  Disclosure (ADR 0020). Its result is stored with the reply as a Connector exchange (ADR 0021). A Context that holds
  Connector content makes the turn tainted: the model cannot create or change Tasks, and an Outward Act asks again.
- The model runs on the user's machine. A mail that goes to it does not cross the Custody Boundary.

## Decision

The reading pane has a "Discuss in chat" button. The backend then opens a new Session and stores, in one write, a fixed
opening Message from the assistant and one Connector exchange on it: the call `gmail_get_message` with the mail's id,
and a result that holds the user's saved draft in its own marked block first and the mail inside the `<connector-data>`
markers last. The result is cut to `context.connector-result` tokens as a stored Lookup result is. The exchange counts
as Connector content, as a chat Lookup does. No Approval is asked, no Disclosure is written and no Extraction is
recorded. The opening Message names no subject and no sender.

The user can remove the mail from the Session. The backend then blanks the exchange as Erase of a Disclosure does.
Replies that quoted the mail stay. The mail-assist sweeper blanks the exchange of a Session the user never wrote in,
once the Session is older than `mail_assist.summary.ttl_days`.

A Session is a mail Session when an exchange hangs on its opening Message. The backend derives this on read and stores
no flag.

## Why

- The user starts the read. The user is the caller, so there is nobody to ask (ADR 0034). The mail goes to the local
  model only, so no Disclosure is due.
- A stored Lookup exchange keeps the mail in part 5 for later turns, marks it as data, and makes the Session tainted.
  The rules of ADR 0020 and ADR 0021 then apply without a new path.
- The draft goes first so that a cut takes the mail and leaves the user's own text whole.
- A Session the user never wrote in is not in the session list. Without the sweeper, its copy of the mail stays and the
  user has no way to reach it.

## Considered options

- **Put the mail in the opening Message.** Rejected. Mail text would be a Message of the assistant, outside the
  markers, and Extraction would read it.
- **Make the model call `get_message` in the first turn.** Rejected. It asks for an Approval for a read the user
  started.
- **A new column that marks a mail Session.** Rejected. The exchange on the opening Message says the same.

## Consequences

- A mail Session cannot create or change Tasks until the user removes the mail.
- Part 5 keeps the exchange at the start of the Session while part 5 holds the whole Session. A longer Session drops it
  with the opening Message, as any old turn.
- "Use as draft" in the web client saves the whole text of a reply as the mail's draft. It asks first when a draft is
  saved. The TUI has no Remove and no Use as draft.
- The sweeper runs only while Gmail is connected (ADR 0038). A mail Session the user never wrote in keeps its copy
  while Gmail is off.
- Erase Everything (ADR 0041) removes the Session with its exchange.
- The client cannot list the mails that have a draft. That needs its own decision. Amended by ADR 0038 (PER-162): the
  web client lists them in the Draft replies folder of the Mail tab.
