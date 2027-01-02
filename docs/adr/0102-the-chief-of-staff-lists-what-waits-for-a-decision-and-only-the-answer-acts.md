# The chief of staff lists what waits for a decision, and only the user's answer acts

Amends ADR 0040 for this Feature only: a background pass may propose, and still never acts.
Amended by ADR 0105: an option can also write a message or plan an Event.

## Context

- Work stops when it waits for a decision that the user does not see. The decision is in a Task, a note, an event or a
  mail, next to many things that need no decision.
- ADR 0040 deferred suggestions, because each one is a decision for the user to make. It says to open the decision again
  when a Round should propose something.
- The Mail Inbox Run (ADR 0074) already proposes acts for a mail. It reads only mail and answers "what do I do with this
  mail".
- A Scheduled Task (ADR 0080) writes an answer as a Message. A Message has no state: it does not close, and the next run
  does not know what the user answered.
- The model server runs one model at a time (ADR 0024). Small local models call tools unreliably, and a reply schema
  works (ADR 0005, ADR 0021).
- A note, an event or a mail can hold text that tells the model what to do.
- Other parts of the assistant can wait for the user too, such as a task handed to a coding agent.

## Decision

The chief of staff is a Feature of its own (ADR 0084), off by default. It keeps a list of Matters. A Matter is one thing
that is stuck on a decision: a question, its context, two or three options, a recommendation with its reason, and the
items it comes from. The client calls it a decision and shows the list under Decisions.

A sweep fills the list. It uses the gate of a Round and its lock, so the two never run at the same time, and it gives
way to a turn. It reads the open Tasks, and what a Round reads: changed notes, their open checkboxes, the events of the
next 24 hours and, with a switch of its own, the newest inbox mails. The program marks the Tasks that are late, due
within 2 days, or unchanged for 14 or 28 days, and shows those first. The Tasks below the top 10 of the Rank come last.
It shows the model only items that it did not show before in their current form, at most 24. The rest waits for the next
sweep. With nothing new, or with as many open Matters as the user allows (5 by
default), it makes no model call.

The sweep makes one model call with no tools and a reply schema. The model first says of every item what is undecided,
then writes the list. The program checks the reply, and says so when nothing in it can be used. A Matter must name an
item that was shown, and have a title and two options. An item belongs to one Matter. The model chooses the act of an
option from a fixed list: record the answer, add a Task, complete the Task, or move its due day by 1 to 90 days. The last
two need a Matter about exactly one Task. Every other act becomes "record the answer". An option that leaves the user something to
do adds it as a Task, unless the Matter is about a Task already.

The user decides on what the Matter says, so a day in it has to be right. The program leaves out a sentence of the model
that names a day or an amount its items do not hold, and the client shows the due day of the item itself.

A sweep writes only its own list. An act happens when the user picks the option and presses Answer. The client says what
the program will do in the program's own words, next to the consequence that the model wrote. An answer is also written
in the description of the Task, but not for a Linked Task: a Sync would send that text to its Connector. When an act is
refused, the Matter stays open.

The user's decisions are read again in two places. A sweep shows the model up to 12 of them, those about the items it
reads first. The model says which one a question repeats and what is new since then. Without anything new the program
drops the question, and with it the program writes the earlier choice under the new question. In a chat the model has a
Lookup, `decisions_search`, that reads the Matters on this machine and changes nothing. Like a Lookup in the Vault it
needs no Approval, and what it returns is marked as data, because it can hold the text of a mail. A note does not
change when the user decides, so a Lookup that reads a note in a chat gets the decisions about that note above its text.
A model does not always look them up, so up to three decisions that share a word with the user's message come with it.
They too can hold the text of a mail. So a change to a Task then asks for an Approval, as after the Lookup, and the
Extraction does not read them.

A Matter closes when the user answers it or says that it needs no decision, when all its Tasks are done or gone, or when
its event is over. One that needed no decision comes back only when its item changes.

Another part of the assistant puts its own questions on the list through the port `DecisionSource`. It gives the
question, the options and the recommendation, and gets the answer. The model does not see these questions, and they do
not count toward the limit.

## Why

- The list has a state that a Message does not have, so nothing is asked twice and an answer closes the question.
- The user asks for this Feature by switching it on. The reason of ADR 0040 against proposals stays true for everyone
  else, and for the Round itself.
- The limit, the dismissal and "no call when nothing changed" keep the list short.
- Injected text can at worst put a wrong question on the list. It cannot choose an act outside the fixed list, and no act
  happens without the user.
- The signals "late" and "unchanged for 14 days" are dates. The program computes them, and the model does not.

## Considered options

- **A prompt in a Scheduled Task.** Rejected. Its answer has no state.
- **The Round writes the Matters.** Rejected. Its one call has a schema with one field, and a user who wants only the
  Latest developments would get the list too.
- **One Matter at a time.** Rejected. The user chose a list they can work through. The limit keeps it short.
- **Free-form acts.** Rejected. The user could not see what an option does.
- **An agent loop with tools.** Rejected, as in ADR 0040.
- **MCP servers as a source.** Deferred. Every call to one asks the user (ADR 0094), and nobody answers in the
  background.
- **The top Matter raised in chat, rules the user writes, and learning from answers.** Deferred until the list proved
  useful.

## Consequences

- Matters are Personal Data. The Audit Export lists them, and Erase Everything removes them. The last 200 closed ones
  are kept.
- The Mail Inbox Run Report stays as it is. A mail can be in both.
- A Matter about a note or a mail does not close by itself when the user settles it elsewhere.
- An act has no undo in this view. The user changes the Task in Tasks.
- `make eval-matters` measures the model's questions on invented lists: how many stuck decisions it misses, and how many
  questions need no decision. Its bar holds before the Feature is on by default.
- Open this decision again when a sweep should act without an answer, or read a source outside the Custody Boundary.
