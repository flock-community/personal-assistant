# A Stance the user wrote is repeated after the last Message

Amends ADR 0043.

## Context

- ADR 0043 puts the Stance of a Mode in the System Framing only. A current Message carries nothing of the Mode.
- The user can write a Stance that sets the form of each reply, such as "only answer in one haiku". The user reports that
  the replies do not keep to it.
- The Stance is one paragraph near the start of a framing of up to 950 tokens. The other paragraphs also tell the model
  how to reply. The turns of the Session, with replies in other forms, stand between the framing and the new Message.
- The engine reuses the cached prompt prefix up to the first changed token (ADR 0018). The current Message is after the
  cached prefix.
- The evaluations run with the Stances the assistant comes with. A Stance the user writes is not evaluated.

## Decision

Context Assembly repeats a Stance the user wrote at the end of the last current Message, after a line that says it holds
for the whole reply. The System Framing keeps the Stance. A Mode the user added and a built-in Mode whose prompt the user
changed are repeated. A built-in Mode with its own prompt and the Onboarding Session are not. The repeat is in the prompt
of the reply only: the stored Message, Extraction and Recall do not have it. Part 5 gives up the tokens it takes, for
Extraction too, so both prompts start at the same turn. A Stance that leaves no room for a chunk of a long input is not
repeated.

## Why

- Without a tool call, the repeat is the last text the model reads before it replies, and both places hold the same Stance. ADR 0043 removed
  the Mode line because the two places disagreed.
- The text is after the cached prefix, so the prefix stays the same between turns.
- The built-in Stances keep the prompt their evaluations measured.
- Extraction reads what the user said. The Stance is not part of it.

## Considered options

- **Repeat every Stance.** Not now. It changes the prompt of Sparring, the default, and no evaluation measured that.
- **Put the Stance at the end of the System Framing.** Rejected. The turns of the Session still stand between it and the
  reply.
- **Check each reply against the Stance and ask again.** Rejected. It takes a second model call for each reply, and the
  first one is already streamed.

## Consequences

- A reply in a Mode the user wrote reads the Stance twice, at most 950 tokens more.
- After a tool call, the result of the call stands between the repeat and the reply. The repeat is not sent again there.
- The effect on the chat model is not measured. Open this again when an evaluation has a Mode the user could write, or to
  repeat the built-in Stances too.
