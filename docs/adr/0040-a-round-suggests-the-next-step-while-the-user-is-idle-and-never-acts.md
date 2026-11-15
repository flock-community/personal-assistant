# A Round suggests the next step while the user is idle and never acts

## Context

- The user wants the assistant to follow their notes, Tasks and mail and to suggest work that fits today's focus and
  their Goals.
- Today's focus is the answer to the Check-in. Recall holds it as an ordinary Message.
- The model server runs one model at a time (ADR 0024). A second model would evict the chat model.
- The mail-assist prefetch already runs outside a Session, gives way to a turn and stores its results (ADR 0038).
- A Lookup or an Outward Act that the model asks for needs an Approval (ADR 0020). Nobody answers an Approval in the
  background.
- Small local models call tools unreliably. A reply schema that the engine enforces works (ADR 0005, ADR 0021).
- A note or a mail can hold text that tells the model what to do.

## Decision

A Round is a background pass outside any Session. It starts only when Rounds are switched on, outside the quiet hours,
when no turn runs, when the user sent no Message for a set number of minutes, when the model server has memory, when
fewer Suggestions are open than the limit, and when the interval since the last Round has passed. It stops when a turn
starts: it cancels the model call in flight and stores no Suggestion. A Round also stops after a set number of seconds.

A Round reads what changed since the Watermark of each source: the Vault notes the user changed, and the Tasks in them.
It also reads today's focus and the Suggestions that are still open. When nothing changed, it makes no model call. It
makes one call to the current chat model, with no tools on offer and a reply schema. The reply is a list of
Suggestions, each with a reason and references to what it read. The references are short handles, which the Round
maps back to notes and Tasks. A Suggestion with a handle the Round did not give is dropped, and so is one with no
reference, unless it is about the focus. A Suggestion with the same kind and references as an open one is dropped.

The Round stores its Suggestions, its outcome and its Watermarks in one transaction in the encrypted database (ADR
0030). No Extraction runs and nothing enters Recall. A Round never makes an Outward Act and never asks for an Approval.
The user can also start a Round in the client. That Round ignores the interval and the quiet hours, but it still gives
way to a turn.

Rounds are off by default. A mail source, when it comes, is off by default too, and reads the inbox with a fixed query
(ADR 0038).

## Why

- No tools and a reply schema need no Approval, and they are a task a local model does well.
- Giving way to a turn and making no call when nothing changed keep the model free for the user.
- References let the user check a Suggestion against its source. Text injected into a note at worst gives a wrong
  Suggestion that the user sees with its source.
- Outside Sessions and Recall, a Round cannot change what the assistant believes about the user.

## Considered options

- **An agent loop with Vault and Gmail tools.** Rejected. A Lookup would need an Approval that nobody answers, and
  small models call tools unreliably.
- **A Round as a Session.** Rejected. Its text would enter Extraction and Recall.
- **Suggestions written into a Vault note.** Rejected. A write needs an Approval, and a list in the client takes the
  user's answers.
- **A separate, smaller model for Rounds.** Rejected. It would evict the chat model.

## Consequences

- Suggestions are Personal Data. The Audit Export lists them. Deleting one is a plain delete, not an Erase.
- The first Task source reads unchecked `- [ ]` lines in Vault notes. A Task module can take its place behind the same
  port.
- Goals are text the user writes in the client. They are not Facts, not Recall and not Priorities, and they do not enter
  the System Framing of a turn.
- Today's focus is the Check-in answer for now. Where a focus set in the client is stored is open.
- The model reads the user's changed notes in the background once the user switches Rounds on.
- Open this decision again when a Round should act without a button, or when Priorities or Commitments exist.
