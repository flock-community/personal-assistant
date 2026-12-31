# Erase Everything destroys all Personal Data and keeps the user's setup

Amended by ADR 0081: with the Vault notes ticked, Erase Everything also takes the text a Mail Inbox Run's Inform added out of the notes Inform made, and deletes such a note when nothing else is in it.

Amended by ADR 0100: Erase Everything also stops the Chore that works, and waits for its step under way.

Amended by ADR 0047: the next Sync brings the Linked Tasks back.

Amends ADR 0001 and ADR 0013.

## Context

- Erase (ADR 0001, ADR 0013) destroys the Facts the user confirmed, and Erase of a Relation (ADR 0033) the Facts about
  one person. Neither destroys a Session or a Message. A user who wants to start again must find and erase every Fact,
  and the Sessions stay.
- The store holds two kinds of rows. Personal Data: Sessions, Messages, session state, Facts with their full-text
  entries and embeddings, Threads, Thread summaries, Relations, requests for an Approval, Disclosures, Connector
  exchanges, Notebook page records, Blocked Calls, the Projects and Tasks the user keeps, what the assistant stored
  about the user's mail (ADR 0038) and the Rounds with their Watermarks and Latest developments (ADR 0040). The user's
  setup: the Approvals that stand for every Session (ALWAYS), the Harness Settings (ADR 0036), the Vault the user
  chose (ADR 0037) and the assistant's name (ADR 0055).
- The Connectors' credentials are not in the store. They are in the environment and in `.env` (ADR 0022, ADR 0023).
- The Notebook folder holds pages the model wrote from Facts, an index and a log, each marked with the owned-by line
  (ADR 0025). Their text is Personal Data.
- Today's focus is not stored on its own. It is the answer to the day's check-in, a Message (ADR 0012).
- Replies, Extractions, Thread summaries, Notebook updates, Rounds and the mail prefetch run in the background. One
  that runs while rows are deleted can write a Fact, a summary, a page or a brief from what it read before.

## Decision

Erase Everything destroys all Personal Data in the store in one transaction, and every file the assistant owns in the
Notebook folder, the index and the log included. It keeps the user's setup: the ALWAYS Approvals, the Harness
Settings, the Vault choice and the assistant's name. An Approval for one Session goes with its Session.

The user starts it on the Privacy Status page of the client and confirms it by typing `ERASE`. The backend checks the
word again (`POST /personal-data/erase`). No model tool reaches it. The client first waits for a batch of captures
already on its way and sends none while the erase runs. After the backend answers, it drops the captures it did not
send and the id of the Session last on screen, and opens a new Session. When no answer comes, it does not say that
nothing was erased: the store or the Notebook folder may be partly emptied, and erasing again is safe, because the
pages are found by their owned-by line.

Erase Everything waits for the reply, Extraction or resumed turn under way and holds the next one until the store is
empty. It waits for the Round under way and holds the next, because a Round reads today's focus and the stored mail
summaries. It then holds the Thread summary writer and the Notebook writer while it deletes. Work queued meanwhile
runs after, against the empty store. The mail prefetch is not held: it writes only what it read from Gmail, which
Erase Everything does not reach, so a summary it stores after is what a new user's prefetch would store.

## Why

- A user who wants a fresh start keeps their Connectors and settings. Setting up Gmail again needs a new OAuth consent
  (ADR 0022).
- One transaction leaves the store whole or empty. SQLite's `secure_delete` and the full-text index's secure-delete
  leave no bytes of the erased rows in the file (ADR 0001).
- The typed word is active Calibration (ADR 0013) for an act that cannot be undone. The backend check makes a request
  without it erase nothing.
- Background work that read a Fact before the erase must not write it back after the erase.

## Considered options

- **Delete the database file.** Rejected. It also deletes the user's setup, and a running backend holds the file open.
- **Erase every Fact through Erase (ADR 0013).** Rejected. The Sessions and Messages stay, and Extraction would write
  the Facts again from them.
- **A command on the backend host.** Rejected for the same reason as in ADR 0013: the user does not work on the
  backend host.

## Consequences

- Erase Everything has no effect on exports or backups that the user already made, or on what a Connector already
  received (ADR 0001, ADR 0020).
- The notes the assistant wrote in the Vault's writable folder (ADR 0037) stay, unless the user ticks the box to erase
  them too (`vaultNotes`). Then, before the store is emptied, each note a `write` Disclosure names is deleted while its
  text is still exactly what the assistant wrote. A note the user changed stays, and the answer counts it. The
  Disclosures are the only record of which notes the assistant wrote, so a later Erase Everything no longer finds them.
- A Page edit not yet read back is lost with its page.
- A voice note still on the phone (ADR 0056) arrives after it as a new Session.
- The next Round reads the Vault as if for the first time: it has no Watermark left. The mail prefetch, when switched
  on, runs at its next wake, because it has no last run left, unless a prefetch ended while the erase ran. That one
  may leave its last-run time, a timestamp without mail content, and the next prefetch then runs at its usual interval.
  It, or a sweep that ended while the erase ran, may also leave its row in the run log, with times and counts but no
  mail content.
- A new table of Personal Data must be added to the statements of `persistence/personal_data.rs`. The adapter test
  fills every table and fails when one is not emptied.
- The Audit Export shows the focus of each day, the whole session state and the part of each Fact, so the user can see
  what goes before they erase it.
