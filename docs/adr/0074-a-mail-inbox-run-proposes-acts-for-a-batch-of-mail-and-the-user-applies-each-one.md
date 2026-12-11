# A Mail Inbox Run proposes acts for a batch of mail, and the user applies each one

Amended by ADR 0075: with the user's standing Approval, a run puts the Gmail label "Assistant" on each mail it takes.
It is the only change a run makes in Gmail.
Amended by ADR 0079: the summary of a run also reads the Notebook pages and Vault notes its mails are about.

## Context

- The user wants to reach inbox zero with the assistant: a short summary of the mail of a period, and for each mail
  the acts that move it out of the inbox (archive, a Task, a note, a reply, and more).
- The Mail tab already has a summary and a spam verdict per mail, asked outside any Session and stored with a cap and a
  TTL (ADR 0038). A background prefetch fills them.
- A Round runs while the user is idle, only reads, and leaves the user nothing to answer (ADR 0040).
- An Outward Act needs an Approval and writes a Disclosure. In a turn that holds Connector content, every Outward Act
  asks again (ADR 0020). A task write in such a turn asks for an Approval too (ADR 0065).
- A Fact is what the user said, paired with the Message it came from. Mail text is written by someone else and is not
  in Recall (ADR 0021, ADR 0034). The Notebook is written from Facts only (ADR 0025).
- The Vault is the user's own notes. The assistant changes a note only on an Approval for each change, and a Vault
  result counts as Connector content (ADR 0037, ADR 0064).
- The Gmail API can add the SPAM label and can trash and untrash a mail under `gmail.modify`. It has no method to report
  phishing. A permanent delete needs full mailbox access and cannot be undone.

## Decision

A Mail Inbox Run takes the oldest inbox mails that no earlier run took, up to a number the user sets (20 by default).
It starts when the user presses Run now, which answers at once while the run goes on, and at the hours of the day the
user sets on the Features page or in `config.toml` (one a day by default, at most 24). Hours missed while the backend
was off or a run was going start one run. It reads, and writes one short summary of the batch and a Proposal for each
mail. A Proposal is Archive or Keep. The run changes nothing in the Tasks or the Vault, and nothing in Gmail except
the label of ADR 0075. The user applies a Proposal with a button on the Mail tab. Each Outward Act and each Vault
change asks its own Approval and writes a Disclosure; one Approval never covers a set. The user can undo every act
applied to a mail.

A run reads the 200 most recent inbox mails and takes the oldest of them that no run took. When the inbox holds more,
the report says that older mail was not read. A mail a run took is never taken again, including a mail the user kept.
A run that finds nothing to take ends without a model call.

A mail the verdict flags as instructing the assistant gets no Proposal, and the report says that the assistant does
not process it. A mail flagged as spam or phishing gets Archive with no reason from the model. A mail without a
verdict gets one first; if that fails, it gets no Proposal and the report says why.

A run stops when a chat turn starts, and ends as failed when the model does not answer. The mails it did not finish
stay untaken for the next run. One run goes at a time; a second request is refused and nothing is queued. The report
shows the latest run that took a mail. A closed row of an earlier run stays in it while it was closed after the latest
run started, so an Archive keeps its Undo. Keep and Skip never replace an Archive. A row whose mail left the inbox
elsewhere is closed as gone when a run or the report sees it. A run keeps the summaries of the newest 30 runs; the
rows stay, because a mail id is how a mail stays taken. Erase Everything stops a running run after the mail in hand
and waits for it.

## Why

- Proposals only: the user wants control first, and a background pass that only reads cannot act on a stranger's text.
- The batch rule (oldest first, a cap, never twice) keeps a batch small enough to finish. A mail handled elsewhere has
  left the inbox and drops out.
- One Approval per act keeps "what is approved is the exact request shown" (ADR 0020).
- A model call for a mail the verdict flags as spam adds cost and no information.

## Considered options

- **Act first on low-value mail and list the acts with an undo.** Rejected for now. The user chose proposals only and
  may change this later.
- **A Gmail label decides the batch.** Rejected. A label the user adds or removes by hand would move mail in or out of
  a run without a record.
- **Mail text as Facts or Notebook pages.** Rejected. A Fact from a mail would put a stranger's text into later turns
  with no Connector-content mark on it.

## Consequences

- The run writes two tables: one row per run, and one row per mail a run took. Both are Personal Data and go with
  Erase everything and the Audit Export.
- The run reads mail in the background after the user switches it on. The mail text goes to the local model between
  markers its text cannot close, with no tools on offer.
- Later stories add the other acts (Task, Waiting-for, Reply draft, Inform, Report spam) and a Gmail label that marks
  the mail a run took. The label amends ADR 0022; it is not part of this decision yet.
- Open this decision again when the user wants acts taken before they see them.
