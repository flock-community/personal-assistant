# A reply the user stops leaves its Messages unanswered and marked interrupted

## Context

- The user can stop the reply being written in a Session. The model call ends and no reply is stored. A batch queued
  behind it is not answered either.
- A stopped Message stays in the history. Without a record, the model reads it on the next turn as a Message it did
  not answer yet, and it can answer it as if nothing happened.
- The client counts a Message without a reply as one that waits for a reply. After a reload it showed the reply
  indicator again for a stopped Message.
- Each user Message is a row in `messages`. Erase removes the row (ADR 0001). The database is encrypted (ADR 0030).

## Decision

When the user stops a reply, the backend marks the user Messages that reply answered, and those of each skipped
batch, as interrupted: a column `interrupted` on their rows in `messages`. The Messages stay unanswered and stay in the
history. In the model input, each interrupted Message in the history ends with the line "[The user stopped your reply
to this message before it finished.]". The Session view returns `interrupted` on each user Message. The client does
not wait for a reply to an interrupted Message and shows "Interrupted" in its meta line.

## Why

- A column on the Message row goes with the row when the Message is erased. It needs no table of its own and no
  separate erase path.
- The note follows the Message it is about, so the model reads it in order. Attachments put their notes after the
  Message text in the same way (ADR 0059).
- The user keeps the Message. A later Message, or a retry, can still use it.

## Considered options

- **Drop the stopped Message from the history.** Rejected. The user decided to keep it.
- **A session event in its own table.** Rejected. It needs its own erase path, and a stop is always about Messages
  that exist.
- **A note in the system framing.** Rejected. The framing does not keep the order of the history.

## Consequences

- A Message stays interrupted after a later reply. The note stays in the history, because the stop did happen.
- A stop that comes after the reply was stored marks nothing.
