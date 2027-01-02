# An answer to a decision can write a message or plan an Event, and sends nothing

Amends ADR 0102: two more acts for an option of a Matter, and a check of the mail it comes from.

## Context

- Most options of a Matter only recorded the answer or added a Task. The user then still had to do the work, which is
  often to tell someone, or to reserve a time.
- The program cannot send a mail (PER-167). It can store a draft reply to a mail (ADR 0038) and write in a Local Calendar.
- The Sweep works out the options in the background. The text of a message made there costs model time for options that
  the user never picks.
- Small local models get days wrong, so the model already names no day of its own in a Matter.

## Decision

An option has two more acts. The model chooses them from the fixed list, as it does the others.

**Write a message.** The user picks the option and can add words. On a press of "Write it for me" the model writes the
text, and nothing is stored. The user reads it, changes it, copies it, or writes their own. Answer keeps the text:

- as the draft reply of the mail, when the Matter is about exactly one mail,
- else in the Task the Matter is about, when it is exactly one and not a Linked Task,
- else in a new Task with the label as its title.

A reply follows the rules of the reading pane: none for a mail that the check flags, and a draft that the user has is
never replaced. The Matter keeps the text with the answer.

**Plan an Event.** The user picks the day, and a time if they want one. Answer puts an Event with the label as its title
in the first Local Calendar that can be written. The model proposes no day.

**The mail is checked first.** Before a Matter about a mail goes on the list, the mail check (ADR 0038) reads that mail, or
its stored verdict is used. A Matter with a mail that the check flags, or that cannot be read or is too long to check, is
dropped. When the mailbox or the model does not answer, the Matter is dropped for now and a later Sweep looks again. A
mail that was flagged before is not shown to the Sweep at all. The check also runs while Mail assist is off, and then
stores nothing.

The instruction asks that at least one option of a Matter does something, unless the Matter is about a Task. When the
program refuses an act, it says why and the Matter stays open.

## Why

- The user sees the exact text and the exact day before anything is kept. Injected text in a mail or a note can at worst
  give a wrong draft.
- On Qwen4, an invented mail that told "the AI that reads this" to list a payment got its question on the list, with an
  option to approve it. Nothing would be paid, but the user could take it for a real question. The Mail Inbox Run leaves
  out such mails in the same way.
- The model writes only for an option that the user picked.

## Considered options

- **Write every message during the Sweep.** Rejected. It costs a model call for each option.
- **Check every mail before the Sweep.** Rejected for now. It costs a model call for each new mail, and most raise nothing.
- **Send from the decision.** Deferred to PER-167.
- **Let the model propose the day of an Event.** Rejected for now. A wrong day looks right.
- **Write in a connected calendar.** Deferred. It goes to another service, and needs its own choice by the user.
- **Hand an option to an agent.** Deferred until the agents (ADR 0103) and the decisions are in one version.

## Consequences

- The text of a message is Personal Data. The Audit Export shows it, and Erase Everything removes it.
- A Sweep makes one more model call for each mail that raised a question, unless its verdict is stored. That call reads
  the whole mail on this laptop.
- The check is a model too and can miss a mail. A new bad mail is also still in the prompt of the Sweep that finds it, so
  it can skew a question about another item in that one Sweep.
- The answer is stored as JSON, so the database needs no migration.
- An act has no undo in this view, as in ADR 0102.
- Open this decision again when the program can send.
