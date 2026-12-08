# A Mail Inbox Run puts the Gmail label "Assistant" on the mails it took, under a standing Approval

## Context

- A Mail Inbox Run reads mail and proposes acts. It changes nothing in Gmail (ADR 0074).
- The user wants to see in Gmail which mails the assistant took.
- The Gmail Connector cannot create a label. `modify_labels` applies only labels that exist (ADR 0022).
- An Outward Act needs an Approval and writes a Disclosure. A button in the client may offer "always", and the model's
  "always" never covers a button, nor the reverse (ADR 0039, ADR 0066).
- A run is a background pass. It has no Session, and no button is pressed for each mail it takes.
- The record of the mails a run took is the local table of rows. A label the user adds or removes by hand must not
  move a mail in or out of a run (ADR 0074).

## Decision

The Gmail Connector has a seventh tool, `label_assistant`. It takes a `message_id` and nothing else. It applies the
label "Assistant" to that message, and creates the label first when the user has no user label of that name. The name
is written in the Connector. No argument, and so no model, chooses another label. The tool is an Outward Act. The
Connector lists the labels on every call and finds "Assistant" without regard to case, as Gmail does. It keeps no
label id between calls, so a label the user renamed or deleted is never written. A call that creates the label and
then fails reports a failure, not a refusal that changed nothing.

A Mail Inbox Run calls `label_assistant` for each mail it takes, after the row of the mail is stored. The call goes
through the OutboundPort as a button act, so the Disclosure is written before the call. The run calls it only when the
user gave the standing Approval, with the origin `button`, for gmail `label_assistant`. The user gives it with the
action "Label the mails a run took" on the Mail inbox run Feature. The Feature gives the action a question that the
client shows before it sends the action: the tool name, its one argument and that every call is written to the
Disclosures. The question is a client step; the backend stores the Approval for any request to the action that reaches
it from the client's own origin. The user takes the Approval back under Approvals, or with the action "Stop labelling
mails". It is off by default.

A label that cannot be put on does not fail the run and is not tried again. The label stays on a mail after the user
handled it. Labels already put on stay when the Approval is taken back. Mails of runs before the Approval get no label.
The label decides nothing: the rows decide the next batch.

## Why

- The user sees the effect of a run in Gmail without opening the assistant.
- One fixed label keeps the new write to one name. The tool cannot reach INBOX, Trash, Spam or another label, and
  the model cannot pick a name.
- A standing Approval lets a background pass write once the user agreed to exactly this request. Each call still
  writes a Disclosure the user can read and erase.
- The call carries the mail id only. No mail text goes to Gmail.

## Considered options

- **`modify_labels` with the label created by the user.** Rejected. The run would depend on a label the user must
  create by hand, with the exact spelling, and `modify_labels` takes any name the model gives it.
- **An Approval for each mail.** Rejected. A run takes up to 200 mails with nobody at the screen.
- **The label decides the batch.** Rejected (ADR 0074).

## Consequences

- ADR 0022 changes: the Connector POSTs to `users.labels.create` for the label "Assistant" when it is missing (so
  again after the user deletes or renames it), besides `users.messages.modify`. The egress test of the
  Connector pins both paths and the one name.
- The port's list of button acts has a third entry, `label_assistant`. The run is the second caller of the button
  act, and the egress test names it.
- The run is the first background pass that makes an Outward Act. Its threat model entry changes. A mail's text does
  not reach the call, so text in a mail cannot change what is sent. A mail the verdict flags is labelled like any
  other taken mail.
- The model is not offered `label_assistant`. The port keeps a list of tools only a button path sends; a call the model
  makes to one is a Blocked Call. The standing Approval of the run is never read for a model call.
- Gmail learns which mails a run took. The Reach of the Feature says so.
- Open this again when the user wants the label removed when a mail is handled, or applied to mails of earlier runs.
