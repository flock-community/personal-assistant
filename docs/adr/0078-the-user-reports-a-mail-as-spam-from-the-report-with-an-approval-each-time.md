# The user reports a mail as spam from the report, with an Approval each time

## Context

- A Mail Inbox Run proposes Archive for a mail the verdict flags as spam or phishing. The user wants to move such a
  mail to Spam in Gmail, and to move it back when the verdict was wrong (ADR 0074).
- `modify_labels` refuses INBOX, TRASH, SPAM, SENT and DRAFT on purpose, and `unarchive_message` refuses a mail in
  Spam (ADR 0022, ADR 0066). The token has the `gmail.modify` scope, which does not prevent a send or a delete, so the
  tool list and the Approval are the controls.
- The Gmail API has no method to report spam or phishing. It can add the label SPAM and remove INBOX with
  `users.messages.modify`. Not verified: whether adding SPAM through the API trains Gmail's filter as the button in
  Gmail does.
- Gmail deletes a mail in Spam after 30 days. A closed row leaves the report when the next run starts, so the row can go long before the mail does.
- A button act offers "always" for a mail the verdict does not flag, and a standing Approval covers the next first
  request of that tool (ADR 0066). A wrong Report spam on a real sender can make Gmail filter that sender's later mail,
  and the assistant cannot see or undo that.
- Only a button path sends `label_assistant`, never the model (ADR 0075).

## Decision

The Gmail Connector has two more tools, `report_spam` and `unreport_spam`. Each takes a `message_id` and nothing else.
`report_spam` adds SPAM and removes INBOX with one `users.messages.modify` POST, and reads nothing first.
`unreport_spam` reads the labels of the mail first and refuses a mail without SPAM before any POST. Then it adds INBOX
and removes SPAM. `modify_labels` still refuses SPAM, and `unarchive_message` still refuses a mail in Spam. Trash and
delete stay refused.

Both tools are for buttons only. They are in the port's list of button acts and in its list of tools only a button path
sends. The model is not offered them, and a call it makes to either is a Blocked Call (ADR 0075).

Report spam and its undo offer once and deny for every mail, whatever the verdict says. They never offer always. The
request carries `alwaysWithheld` `NEVER` so the client can say why. A request with always is answered "not offered", no
standing Approval is stored for these tools, and none is read for them. The client asks for each call, the backend
writes the Disclosure before the call is sent, and the Approval of Report spam says that Gmail deletes mail in Spam
after 30 days. As for archive (ADR 0066), the backend does not bind an answer to an earlier question: it accepts a
once answer on a first request from any client the origin check lets through, so a local client that is not a browser
can send one.

Before Not spam asks, the backend reads the mail. For a mail that is not in Spam it asks nothing, writes no Disclosure
and answers that nothing was changed. A mail it cannot read goes on to the Connector, which refuses a mail without
SPAM before any POST.

In a Mail Inbox Run Report every open row, and every kept or skipped row, has a Report spam button. The Proposal of a
mail the verdict flags reads "Archive or Report spam". An archived row has no Report spam: its undo would put the mail
in the inbox, not back in the archive. Nor does an applied row (ADR 0076): the button is hidden, and the store does not
close an applied row as `spam`, so the Tasks keep their Undo all. A reported row is closed as `spam`. It stays in the report as an archived row does, with Undo, until the next run starts, and
its mail is not taken again. Undo is the undo tool. The reading pane of a mail in Spam shows "Not spam", the same act as
Undo, so the way back stays open after the row has left the report. There is no key for Report spam.

## Why

- A move to Spam is one way to act on spam, and the user can see and reverse it from the mail itself.
- Two fixed tools keep the new write to one label and one pair of POSTs. No argument chooses a label.
- An Approval each time keeps a wrong report from repeating. The assistant cannot see the effect on later mail from the
  same sender, so no standing Approval covers it.
- The 30 days and the "Not spam" button make the loss of a mail in Spam a thing the user knows before and can avoid.

## Considered options

- **Report spam with always for a mail the verdict does not flag, as Archive.** Rejected. The verdict is a hint, and a
  wrong report has an effect on the filter that the user cannot see.
- **Let `modify_labels` add SPAM.** Rejected. The model could move mail to Spam, and the tool would also reach TRASH.
- **Move the mail to Trash.** Rejected. Trash is a delete in effect and the Connector keeps refusing it.

## Consequences

- ADR 0022 changes: the Connector may add and remove SPAM, through two tools. The egress test of the Connector names the
  literal "SPAM" on two lines of the Gmail module only, and the constant in the two tools and one read of the labels.
- ADR 0066 changes: a button act can offer once and deny only for every mail.
- ADR 0074 changes: a row can be closed as `spam`, and a report keeps it.
- The port's list of button acts has five entries. The mail act service is the caller of the two new ones.
- Gmail learns which mails the user reported. A wrong report on a real sender can make Gmail filter that sender later.
- Open this decision again when the Gmail API reports spam to the filter, or when the user wants a standing Approval.
