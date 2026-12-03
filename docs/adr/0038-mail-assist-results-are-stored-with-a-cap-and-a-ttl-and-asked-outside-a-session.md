# Mail-assist results are stored with a cap and a TTL and asked outside a Session

Amends ADR 0034 (the Mail tab).
Amended by PER-162: `GET /mail/drafts` lists the mails with a saved draft, shown as the Draft replies folder.
Amended by ADR 0069: Mail assist has a switch on the Features page, `mail_assist.enabled`; off, nothing new is written.
Amended by ADR 0066: a fourth kind, `triage`, holds the one-act proposal, under the summary's cap and TTL; a verdict
that flags a mail, or no verdict, takes "always" away from a button act.

## Context

- The Mail tab (ADR 0034) reads Gmail for the user and sends nothing to the model.
- The user wants a summary of a mail, a verdict on it (spam, phishing, or text that instructs the assistant) and a draft
  reply. A model call for each mail is slow, so the result must be kept.
- Mail text is written by someone else. It reaches the model as data inside the `<connector-data>` markers.
- The database is encrypted (ADR 0030). The model runs on the user's machine, so a mail does not cross the Custody
  Boundary when it goes to the model.
- The model server can refuse a request when it has no memory (ADR 0052).

## Decision

A summary or a verdict is asked outside any Session. One prompt builder in the domain wraps the mail text. The call goes
to the current chat model (ADR 0024) with no tools on offer. No Extraction runs and nothing enters Recall.

The result is stored in the table `mail_assist` of the encrypted database: one row for each mail and kind (`summary`,
`verdict`, `draft`), with the model that wrote it. A second request for the same mail and kind reads the row and makes
no mailbox call and no model call.

Each kind has a cap and a TTL. The TTL counts from `updated_at` and applies to all three kinds. When summaries or
verdicts are over their cap, the sweeper deletes the oldest by `updated_at`. A draft is never deleted to make room. A
new draft over the cap is refused, also after the user lowers the cap.

A background task runs a sweeper and a prefetch. The prefetch is off by default and runs only after the user switches it
on. Before that, no mail goes to the model in the background. The prefetch writes the summary and the verdict of inbox
mails that have none, at most a set number of mails in one run. Both keep their last run time in the database, so a
restart inside the gate does not run them again. The prefetch writes its last run time at the end of a run. A run that a
turn or a refusal of the model server stopped does not count, so the next wake continues it. The prefetch does not start
while a turn runs and stops when a turn starts. It cancels the model call in flight and stores nothing from it. It also
skips its run while the model server has no memory. When Gmail is not connected, the task does not start.

A mail longer than the room in the model window is cut. The cut keeps the closing marker and adds a note. The room is
the window minus the reply budget and a safety margin, because the token count is an estimate. When the room cannot
hold even the headers, the markers and the note, no call is made, the result is "Model unavailable" and nothing is
stored.

The verdict has the answers of the model and the result of the authentication check. The check reads only the topmost
`Authentication-Results` header. Its authserv-id must be `mx.google.com`. The DMARC result decides. Without a DMARC
result, a fail of SPF or DKIM gives "fail" and anything else gives "missing". The verdict also stores the `header.from`
domain of the DMARC result. A quote or a comment that is not closed makes the header unreadable. The result is then
"missing".

The Mail tab is no longer read-only. This amends ADR 0034, which says the tab is read-only. The prefetch reads mail
that the user did not open and sends it to the local model.

Deleting the rows of one mail is a plain delete. It is not an Erase.

## Why

- A stored result makes the second read free and lets the sweeper bound what the assistant keeps about the user's mail.
- A cap and a TTL stop the table from growing without a limit. A draft is work the user wrote, so a cap never deletes
  it.
- A one-shot call needs no Session, no Approval and no Disclosure. The mail goes to the local model only.
- The prompt builder is the one place that marks mail text as data. A body that holds the end marker cannot close it.
- Stored last run times and the turn check keep the task out of the way of the user.

## Considered options

- **Ask inside a Session.** Rejected. A mail would enter the Session, Extraction and Recall.
- **Keep the rows only in memory.** Rejected. The result would be lost at each restart.

## Consequences

- Rows stay when the user later switches Gmail off, until the user deletes them or switches Gmail on again. The task
  does not run without Gmail, so no sweep runs either.
- The verdict reads only the `Authentication-Results` header that Gmail adds. A header that the sender wrote does not
  count.
- The topmost header is the one of Gmail only for mail that Gmail received through its own mail servers. Mail fetched
  by POP, imported mail and sent mail can carry a header the sender wrote first. A later change can check the position
  of the header against the `Received` headers of Gmail.
- The flags and the reason of the verdict are the opinion of a model about text that an attacker may write. They are
  hints for the user. No tool, no send and no trust decision of the prefetch depends on them.
- The client never shows a verdict of false and false as "safe". It shows the authentication result and its domain next
  to the flags.
- A stored summary or reason that goes back into any model context is wrapped with `wrap_connector_content`, as the
  mail itself is.
- A lowered `wake_minutes` applies after the current sleep of the background task.
- The Audit Export lists every row of `mail_assist`.

## Amendment: the sweeper blanks unused mail Sessions (ADR 0058)

A mail that the user attached with "Discuss in chat" is stored in its Session. Each sweep also blanks that copy in every
Session the user never wrote in that is older than `mail_assist.summary.ttl_days`. The sweep logs only the count.

## Amendment: a run log, and the origin of each row (PER-152)

Each run of the sweeper and the prefetch adds one row to `mail_assist_run_log`: the task, the start and end time, how it
ended (`done`, `stopped` for a turn or a switch-off, `refused` for memory, `mailbox_error`, `failed`), and its counts.
The sweep counts the rows it deleted and the Sessions it blanked, the prefetch the mails it handled and skipped. The log
holds counts and times only, no mail id, subject or sender. Each write keeps the newest 500 runs, so a prefetch that
fails at every wake cannot grow the log between two sweeps. `mail_assist_runs` stays the gate: a prefetch that stopped
is logged and does not move it. Each `mail_assist` row records whether the prefetch or the user asked for it; a row
stored before this has no origin. The Audit Export lists the runs on the Mail assist page, oldest first, also when there
are no rows. The run times are Personal Data: they show when the user's mailbox was read. Apart from the trim to 500,
only Erase Everything deletes rows of the log, and a run that ends while the erase runs can leave its row after it (ADR
0041).

## Amendment: the Draft replies folder lists the drafts (PER-162)

`GET /mail/drafts` lists the mails with a saved draft, newest `updated_at` first, 25 a page. The page is read from an
offset. Each mail's From, Subject and Date come from Gmail, one read per mail; the snippet is the draft. A mail that
Gmail does not return is listed with the subject "Gmail did not return this mail", so its draft can still be
discarded. Gmail answers a deleted mail with the error it gives for a failed read, so the two are not told apart, and
one failed read does not fail the page. The web client shows the list as the Draft replies folder of the Mail tab, and
the message at the draft cap points to it. Without Gmail the list is empty, as a search is. The TUI has no such list.
