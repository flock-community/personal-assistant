# A Proposal can be a Task, and the user applies a set and undoes all of it

## Context

- A Mail Inbox Run Report offers Archive or Keep for each mail (ADR 0074). A mail often needs more than one act, for
  example a Task and Archive.
- A Task is local. The user presses the button that makes it, so it needs no Approval. Archive is an Outward Act with
  its own Approval (ADR 0066), and one Approval never covers a set (ADR 0020).
- A title and a due day that the model writes come from a stranger's mail. The model reads that mail between markers and
  its answer is a hint (ADR 0038).
- The Gmail Connector has no read of a thread. Its search lists mails, each with the thread it belongs to.

## Decision

A Proposal is Archive, Keep, a Task or a Waiting-for. The model proposes the first three: its answer to the triage prompt
is one act, and for `task` also a title and a due day. A Task Proposal comes with Archive. A Waiting-for is added by the
run to a mail when the newest mail the user sent in its thread is newer than the mail. The run reads the Sent folder once
(the newest 100 mails), with the fixed search `in:sent`, and keeps the answer in the row of the mail. Its Task is
"Waiting for <sender>", due 3 working days (Monday to Friday) after the day the report is read.

The report shows each Task Proposal with a tick, a title and a due day, all of which the user can change. Apply makes one
local Task for each ticked one, in no Project, and puts the link to the mail (`#/mail/<id>`) as its description: nothing
else from the mail goes into a Task. The row is closed as applied and the mail stays in the inbox. The client sends
Archive after Apply, if it is ticked, through the button act of ADR 0066: it asks its own Approval. A denied Archive leaves
the Tasks and the mail in the inbox. Apply is refused for a row that has no Proposal, that Keep or Skip closed, or that
was applied and not undone. When a Task cannot be made, the Tasks Apply made before it are removed again and the row
stays open.

Undo all removes every Task Apply made for the mail, also one the user changed since, and opens the row again. For an
archived mail the client sends the Unarchive first, which asks its own Approval, and then Undo all. The Undo of the archive after Apply leaves the row applied. A Task in an archived Project is not deleted (answer 409 `mail-run-undo-archived`): the user brings the Project back first, and the Tasks stay recorded. A Task that is a Linked Task, or whose create waits for a Connector, is not deleted either (answer 409 `mail-run-undo-linked`): no delete reaches the Connector, the other Tasks and the draft are removed, and the row stays applied until the user deletes that Task in Tasks and presses Undo all again. Apply and Undo all run one at a time, so two windows do not make the Tasks twice.

A title is one line of at most 120 characters, without control characters; a Task Proposal without a title gets the
subject of the mail. A due day that is not a date, is in the past or is more than a year ahead is left out. A Waiting-for
is not proposed when a newer mail of the other side is in the inbox.

A listing of Tasks that holds a Task a run made is Connector content (ADR 0048): the Task's title is text of a stranger's
mail. Each write of a task tool in that turn asks for an Approval (ADR 0065).

## Why

- A Task made from a button needs no Approval; a set that holds an Outward Act asks the Approval of that act, as every
  button act does.
- The Task first, then Archive: a denied Archive must not undo work the user asked for.
- The description holds the link only, so no mail text reaches a Task a later turn reads.
- The user sees the title and day before Apply. The stored act does not decide anything.
- A search for the Sent folder is a Lookup that exists. The result lists a thread for each mail, so no new tool is needed.

## Considered options

- **Apply sends Archive too, in one request.** Rejected. The Approval card is the client's, and the first Archive request
  answers "approval needed" after the Tasks exist. Two requests keep one Approval for one act.
- **Waiting-for as a Gmail label.** Rejected. A label changes the mailbox and needs an Approval; a Task does not.
- **The model decides Waiting-for.** Rejected. The thread read answers it without a model call.

## Consequences

- `mail_inbox_run_mails` gets the value `applied` for `closed_as` and the column `waiting_for`; `mail_inbox_run_acts`
  records the Tasks (migration V40). It goes with Erase Everything.
- The Connector's search results carry the `thread_id` of each mail.
- The triage prompt answers a title and a due day, and the prompt names today's date.
- A reply of the other side that is not in the inbox any more is not seen: Waiting-for is a hint the user can untick.
- Open this decision again when the user wants Apply to archive in one request, or when a Task title reaches a model
  turn in a way that needs a mark as Connector content.
