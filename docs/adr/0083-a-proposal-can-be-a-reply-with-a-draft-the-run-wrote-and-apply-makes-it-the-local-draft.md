# A Proposal can be a Reply with a draft the run wrote, and Apply makes it the local draft

## Context

- A mail that needs an answer got the Proposal Keep with the model's reason (ADR 0076). The user wrote the reply in the
  reading pane, with the model's help (ADR 0066).
- A local draft is a `draft` row of `mail_assist`. The number of drafts has a cap, and a new draft over it is refused
  without deleting any other (ADR 0066). A draft lives for its lifetime setting and is listed in Draft replies.
- The text of a reply comes from the model, which reads the mail between markers. It is a hint (ADR 0038).
- Apply and Undo all make and remove a set of acts (ADR 0076).

## Decision

The model may answer `reply` to the triage prompt. For such a mail the run writes the draft with the reply prompt of the
reading pane, without a current draft and without an instruction. It stores the text in the mail's `triage` row, as a
field of the Proposal. No `draft` row exists until the user applies.

The report shows a Reply Proposal, for a mail whose draft was written, with the Archive Proposal beside it. The Reply is
ticked and the Archive is not. The report shows the draft text under the Reply line, read-only: the user reads it before
Apply and changes it in the reading pane after Apply. A mail whose draft could not be written shows Keep, as before. A row
that a report as spam closed offers no Reply.

Apply with Reply ticked saves the stored text as the local draft of the mail. The text comes from the stored Proposal; the
request carries none. The save makes a draft only when the mail has none, in the same transaction as the check, so a draft
the user saved a moment ago is not replaced. Then the row is applied, like a Task row. The client opens the mail on its
saved draft, scrolls to it, and does not move on to the next mail. Nothing is sent, and the only requests to Gmail are the
reads that every draft save makes. A Reply Proposal that was swept before Apply is answered as a row that changed (409
`mail-run-apply-refused`).

- A mail with a saved draft keeps it. Apply writes nothing, and the row counts as applied.
- At the draft cap the whole set is refused: Apply saves the draft first, answers 409 `mail-run-drafts-full`, makes no Task
  and deletes no draft. The row stays open. The client says so and links to Draft replies.
- When a Task cannot be made after the draft, the draft Apply made and its record are removed with the Tasks.

Apply records the draft it saved, with its full text, in `mail_inbox_run_drafts` (migration V45), and keeps the record until
Undo all or Erase Everything. Undo all deletes that draft when its text is still the recorded text. A draft the user
changed since, and a draft that existed before Apply, stay. The Undo of an Archive or of a report as spam after Apply
leaves the row applied and keeps the record.

## Why

- The draft is made once, during the run, with the prompt that exists. The user presses nothing to get it.
- A draft the user does not apply counts toward no cap and stays out of Draft replies, so a run of 20 mails does not use
  up the cap.
- Showing the text lets the user judge the Reply before ticking it. The text is still a hint from a stranger's mail.
- Comparing the text with the recorded text is the one way to know that the user changed the draft. Undo all then never
  deletes the user's words.
- A refusal of the whole set at the cap leaves nothing half applied, so the user can discard a draft and apply again.

## Considered options

- **Save a `draft` row in the run.** Rejected. Twenty mails use the cap, and the user has not chosen any of them.
- **Send the text with Apply.** Rejected. The stored Proposal is the one source, and Apply cannot be given another text.
- **Delete the oldest draft to make room.** Rejected. ADR 0066 refuses to delete a draft for a new one.
- **Apply the other acts at the cap and leave Reply out.** Rejected. The row would close as applied and the Reply could
  only be tried again after Undo all.

## Consequences

- `mail_inbox_run_drafts` holds mail-derived text without a lifetime, until Undo all or Erase Everything. It goes with
  Erase Everything. The text in the `triage` row goes with its sweep and with Erase Everything as the row does now.
- A Reply text is written for each mail the model proposes `reply` for, so a run makes one more model call for such a mail.
- The `MailProposal` of the contract has the field `draft`.
- A later migration that rebuilds `mail_inbox_run_mails` must move `mail_inbox_run_drafts` aside, as it does for the acts.
- Open this decision again when the user wants to change the text in the report before Apply.
