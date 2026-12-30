# The user archives a mail from the Mail tab with a button act and an Approval

Amends ADR 0022, ADR 0034, ADR 0038 and ADR 0039.
Amended by ADR 0094: the acts work for each mail account; one that is not Gmail has no sender check to withhold "always".

## Context

- The Mail tab reads Gmail for the user (ADR 0034). The user wants to archive the open mail, undo that, and move an
  archived mail back to the inbox, without asking the assistant.
- In Gmail, archive removes the INBOX label. The mail stays in All Mail. Undo adds INBOX again.
- The Gmail token has `gmail.modify`, which also allows send and delete (ADR 0022). The tool allow-list and the
  Approval are the controls against both. `modify_labels` refuses INBOX, TRASH, SPAM, SENT and DRAFT on purpose.
- ADR 0039 decided that an Outward Act the user starts with a button offers "always". No button act existed until
  now.
- The Mail tab has no Session. An Approval for "this Session" has nothing to end with.
- Mail assist stores a verdict on a mail (ADR 0038): whether the model thinks it is phishing or holds instructions for
  the assistant. The verdict is a hint and controls nothing by itself.
- A Disclosure can belong to no Session (ADR 0049).

## Decision

Archive and its undo are the first button acts. The Gmail Connector gets two Outward Acts: `archive_message` removes
INBOX from one message, and `unarchive_message` adds it. Each takes only `message_id`. No other tool reaches INBOX, and
`modify_labels` still refuses it.

`unarchive_message` is for archived mail only. The Connector reads the labels of the mail first and refuses a mail in
Trash, Spam or Drafts before any POST. The model gets the same refusal. The client offers Move to inbox only for a mail
that is out of the inbox and in none of those three. A mail with SENT is not refused: a mail you sent to yourself has
INBOX and SENT, and Archive and its Undo both work for it. A sent mail out of the inbox is offered Move to inbox.

A button act offers "once", "always" and "deny", never "this Session". It offers "once" and "deny" only when the stored
verdict flags the mail, when the mail's sender check failed (`auth: fail`), or when the mail has no stored verdict. An
"always" the user gave earlier does not cover such a mail. This holds for archive, undo and Move to inbox alike.

Each standing Approval has an origin: `model` or `button`. A model call reads model grants only. A button act reads
button grants only. Archive and its undo are two tools, so each has its own grant. In a Session the model is offered
both tools with "once", "this Session" and "deny".

No pending Approval is stored for a button act. The first request answers "done", when a button grant covers it, or
"approval needed" with the exact request and the offered choices. The client shows the Approval in the reading pane and
sends the request again with the answer. The backend decides the offered choices again on that request and refuses any
other choice. On "always" it stores the button grant once the act was sent, under the id its Disclosure names, also when
the call failed after the Disclosure. A send the port refuses stores no grant. On "deny" it does nothing. A "once" act
gets a fresh ApprovalId for its Disclosure, and no row is stored under that id.

A sent act writes a Disclosure without a Session and without a reply, before the call. The Disclosure stays when the
call fails, and the client says that the change may have been made. When the Connector refuses the call before any
change, or Gmail answers it with a 4xx, the backend answers `mail-act-refused` and the client says that nothing was
changed. That Disclosure stays too: the read of the labels did leave the machine. A refused call stores no grant. The Disclosures list shows "Mail tab" where it names
the Session.

On demand, the model proposes one act for the open mail: archive, reply, task or keep, with a reason. The call is made
outside any Session with no tools on offer, as for a summary (ADR 0038). The proposal is stored in `mail_assist` as
kind `triage`, under the cap and TTL of the summary. It is not prefetched. A proposal changes nothing in Gmail: each of
its buttons does what the same button does elsewhere, and Archive asks for its Approval.

The proposal follows the rule of the Run: a mail the stored verdict flags for spam or phishing or for assistant
instructions gets no proposal, and the backend answers `mail-flagged`. For a mail without a stored verdict, because it was
never checked or its verdict expired, the verdict is asked first, also when a proposal is stored, and the same rule
applies to it. The stored parts of a mail carry a stored proposal only beside a stored verdict that does not flag it. The panel says in one sentence why there is no proposal.

## Why

- The user pressed the button, so "always" adds no surprise for a mail the user can judge (ADR 0039).
- A mail flagged as phishing or as instructions for the assistant is the case where the user should look again. So is
  a mail whose sender check failed: its sender may be forged. A mail with no verdict was not checked, so the backend
  cannot tell.
- A proposal for a flagged mail would put the model's advice next to a mail that may be written to steer it.
- Move to inbox on a mail in Trash, Spam or Drafts would take it out of that place in effect, which is not undo. The
  refusal sits in the Connector, so the model cannot do it either. SENT is not a place a mail leaves: adding INBOX to a
  sent mail keeps it in Sent, so the refusal would only break Undo for a mail sent to yourself.
- A grant given to a button must not let text that the model read archive mail, and a grant given to the model must
  not act for the button. The origin keeps the two apart in one table and one list in Privacy Status.
- Two tools for INBOX keep `modify_labels` unable to archive. The egress test can check that INBOX appears once.
- A pending Approval row needs a Session to resume. A button request carries its own answer, so nothing is stored
  that could go stale.
- The Disclosure before the call makes the record true also when the call fails half way.

## Considered options

- **A local "done" mark in place of archive.** Rejected. The mail stays in the Gmail inbox on every other device.
- **INBOX in `modify_labels`.** Rejected. The model could then archive with a tool whose Approval shows label names,
  and the allow-list of system labels would grow.
- **Bulk archive.** Rejected for now. One mail at a time keeps each Approval about one request the user sees.
- **"This Session" for a button act.** Rejected. The Mail tab has no Session.
- **A stored pending Approval for a button act.** Rejected. See Why.

## Consequences

- The Connector has six tools. It still sends only GET requests and one POST, to `users.messages.modify`. Its source
  names TRASH, SPAM and DRAFT only in the one list that `unarchive_message` compares against, does not name SENT, and
  no request adds or removes any of the four. It names no send, trash, draft or delete path.
- `MailMessage` says whether the mail is in the inbox and whether it is archived. The client offers Archive on an inbox
  mail and Move to inbox on an archived mail. After an archive, Undo and Next mail stay as buttons; the next mail does not open by itself.
- The inbox list in the client drops an archived mail and takes it back on undo. Other lists keep it: it is still in
  All Mail.
- Every standing Approval made before this change is a model grant. Privacy Status lists both origins and revokes each.
- A button act is not a Session turn: no Extraction, no Recall, no tainted context. The rule that a tainted turn asks
  again (ADR 0020) does not apply to it.
- Keys, a toast after archive, opening the next mail by itself, bulk archive and a Task linked to a mail are later
  changes.
