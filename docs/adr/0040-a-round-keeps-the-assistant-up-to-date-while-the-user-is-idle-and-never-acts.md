# A Round keeps the assistant up to date while the user is idle and never acts

Amended by ADR 0049: a Sync may act in the background; a Round still never acts.
Amended by ADR 0069: Rounds are switched and set on the Features page.
Amended by ADR 0080: the Round is the built-in Scheduled Task "Latest developments" of a scheduler that also runs the
user's tasks.
Amended by ADR 0102: the chief of staff, a Feature of its own, may propose; a Round still proposes nothing.

## Context

- The user wants the assistant to know what is going on in their notes, calendar and mail without asking.
- The user's first priority is zero cognitive load: the feature should be invisible, apart from a switch in the
  settings. A list of proposals to answer is more work, not less.
- Today's focus is the answer to the Check-in. Recall holds it as an ordinary Message. A turn already reads it next to
  the time line.
- The model server runs one model at a time (ADR 0024). A second model would evict the chat model.
- The mail-assist prefetch already runs outside a Session, gives way to a turn and stores its results (ADR 0038).
- A Lookup or an Outward Act that the model asks for needs an Approval (ADR 0020). Nobody answers an Approval in the
  background.
- Small local models call tools unreliably. A reply schema that the engine enforces works (ADR 0005, ADR 0021).
- A note, an event or a mail can hold text that tells the model what to do.

## Decision

A Round is a background pass outside any Session. It starts only when Rounds are switched on, outside the quiet hours,
when no turn runs, when the user sent no Message for a set number of minutes, when the model server has memory, and
when the interval since the last Round has passed. It stops when a turn starts: it cancels the model call in flight and
stores nothing. A Round also stops after a set number of seconds.

A Round reads a capped set of recent items: the Vault notes the user changed in the last day, the note tasks in them
(their open `- [ ]` lines), the Calendar events of the next 24 hours, and, when its mail source is switched on, the
newest inbox mails.
For a mail it reads the sender, the subject and the date, and the stored mail-assist summary or else the snippet, never
the body. It reads the inbox with a fixed query through the mail Connector, with no Approval, like the prefetch (ADR
0038); the mail source is off by default. Each source keeps a Watermark, and an item after it is marked new.

The Round then makes one call to the current chat model, with no tools on offer and a reply schema with one field: a
brief of at most about 150 words, cut at 200, that relates what it read to today's focus. Note text, events and mail
sit between markers their text cannot close. This brief is the Latest developments. When the Round reads the same as
the current brief was written from, on the same day, it makes no model call.

The new brief replaces the previous one as current. The Round stores it, its outcome and its Watermarks in one
transaction in the encrypted database (ADR 0030), and keeps the last 20 briefs for the Audit Export. A turn outside
Onboarding reads the current brief after the focus line, between its own markers, named as the assistant's own summary
of outside data. A brief from an earlier day or older than 24 hours is left out. Extraction does not read it, so it
creates no Facts and nothing of it enters Recall. While the brief was written from mail, it counts as Connector content
in that turn (ADR 0020 amendment).

The client shows the Rounds settings, with the mail source as a switch of its own, and one read-only line: when the last
Round ran, the brief behind a disclosure, and "Run now". A Round the user starts ignores the switch, the interval, the
idle time and the quiet hours, but it still gives way to a turn.

## Why

- A brief the assistant reads itself asks nothing of the user. The help shows up in the conversation the user has
  anyway.
- No tools and a reply schema need no Approval, and they are a task a local model does well.
- Giving way to a turn and making no call when nothing changed keep the model free for the user.
- Text injected into a note, an event or a mail can at worst skew the brief. The brief reaches the turn as data, and
  from mail as Connector content, so it cannot make an Outward Act happen without the user.
- Outside Sessions, Extraction and Recall, a Round cannot change what the assistant believes about the user.

## Considered options

- **Suggestions: next steps the user accepts, dismisses or snoozes.** Deferred. Each one is a decision the user has to
  make, which is the cognitive load the user wants gone. It can come back on top of the same Rounds, with the Latest
  developments as its input.
- **An agent loop with Vault and Gmail tools.** Rejected. A Lookup would need an Approval that nobody answers, and
  small models call tools unreliably.
- **A Round as a Session.** Rejected. Its text would enter Extraction and Recall.
- **The brief as Facts in Recall.** Rejected. It is the assistant's summary of other people's text, not something the
  user said, and it goes stale within a day.
- **The brief in the System Framing.** Rejected. The framing stays the same between turns so its prefix is cached (ADR
  0018); the brief changes during the day.
- **A separate, smaller model for Rounds.** Rejected. It would evict the chat model.
- **A brief the user edits, and Goals.** Deferred. They add things for the user to maintain.

## Consequences

- The Latest developments are Personal Data. The Audit Export lists the kept briefs. They are deleted by the cap, not
  by an Erase.
- Note tasks are not the Tasks of the task list, which a Round does not read yet. Reading the top of the Rank is a
  later step behind its own switch.
- With the mail source on, a Round sends the fixed inbox query to Gmail in the background, without an Approval or a
  Disclosure.
- The model reads the user's changed notes, note tasks and calendar in the background once the user switches Rounds on.
- Open this decision again when a Round should propose or do something, or when Priorities or Commitments exist.
