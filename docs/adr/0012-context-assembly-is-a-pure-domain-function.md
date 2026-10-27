# Context Assembly is a pure domain function with a fixed contract

## Context

- Small models call memory tools unreliably, and less as sessions grow.
- Models defend views framed as their own earlier judgments.
- Restating the resolved intent every turn reduces multi-turn degradation.
- Constraints dropped from a summary raise violations from 0% to 38%.
- Inference engines reuse a cached prompt prefix up to the first changed token.

## Decision

A domain `ContextAssembler` builds each prompt from seven parts in a fixed order: system framing, preferences, the
active Thread with its Lexicon, recalled prior conclusions, verbatim turns, session state, and the current Message.
Parts that change least come first. Each part except the verbatim turns has a cap; the turns get what the window has
left.

The assembler is a pure function. The application service calls the store ports and the `ModelGateway` (ADR 0002) and
passes the selected parts, a `TokenCounter` and the budgets in, so the same inputs always give the same prompt.

The model sees recalled Facts as neutral dated records, never as its own earlier conclusions, and only Facts that are
currently valid. Session state carries what must survive a turn leaving the prompt: intent, language, constraints,
decisions and open questions. The assistant does not summarize a dropped turn.

At session end, and after 30 minutes without a Message from the user, the backend computes the close-time Facts of the
session (ADR 0011). Each computation replaces the one before.

Window size, the caps and the recall thresholds are configuration. The v0 default window is 16k.

`docs/spec/context-assembly.md` holds the budgets, the turn window, long-input chunking, the chat message shape and the
configuration keys.

## Why

- Pre-injection does not depend on the model choosing to recall.
- Neutral records let the model revise a past conclusion.
- A session-state schema makes what survives explicit and reviewable.
- A pure function is testable: same store and session, same prompt.
- A part order by rate of change keeps the cached prefix alive over several turns.

## Considered options

- **Memory tool, alone or beside pre-injection.** Rejected. Called unreliably at our model size. Open again if recorded
  sessions show missed recalls.
- **Free-form summary.** Rejected. Drops constraints silently.
- **Consolidate only on overflow.** Rejected. Session state lags.
- **Silent recall.** Rejected. The user cannot see or correct it.
- **Framework history management.** Rejected. It makes these decisions for us. Where a framework needs a memory
  interface, we implement it over our store.

## Consequences

- Anything that must survive a session needs a session-state field.
- Extraction adds one model call per turn. A fast user reply waits for it.
- Extraction errors are silent and persist for the session. Before v0 ships, build an evaluation set of recorded
  sessions with the expected session state. Check that each stored constraint still matches the Message it came from.
- Part 5 holds fewer than 8 turns when 8 do not fit past the block start. The block-aligned start buys cache reuse and
  costs the guarantee of a minimum turn window.
- An input over part 7's limit reaches the model in chunks, and the chunks before the last ones arrive as earlier turns.
  The user gets one reply, after the whole input.
- Window size, budgets, the Thread and topic-shift thresholds, and the recall age weight are tuned from measurements.
- Backstory is absent unless recall finds it. If sessions show the assistant missing Backstory that matters everywhere,
  we open part 2 again.

## Amendment: Recall and Extraction (ADR 0015)

ADR 0015 changes three rules of this ADR. Recall fires before every reply and searches all Statements, instead of
firing at session start and on a topic shift. Part 3 shows every matching Thread instead of one active Thread.
Extraction runs as a second turn after the reply, so the reply no longer waits for it.

## Amendment: the time and the place (ADR 0018)

ADR 0018 adds one rule to the chat message shape. The current time is a line at the start of the first current Message,
before the part 6 block. The System Framing holds no value that changes between turns.

## Amendment: Backstory (ADR 0019)

ADR 0019 opens part 2 again. Part 2 holds the Preferences and then the Backstory, each with its own cap. Recall leaves
out only the Facts that part 2 shows. The consequence "Backstory is absent unless recall finds it" no longer holds.

## Amendment: parts 3 and 4 move to the current Message (PER-74)

The system message is parts 1 and 2 only. Parts 3 (matching Threads), 4 (recalled Facts) and 6 (session state) are
labelled blocks at the start of the first current Message, in that order, after the time line and before the user's
text.

Recall fires before every reply and searches all Statements (ADR 0015), so parts 3 and 4 change on almost every turn.
With them in the system message, a cached prompt prefix broke at part 3 or 4 on 35 of 39 turns of a 40-turn synthetic
Session, and 71% of prompt tokens were reprocessed each turn (109,957 of 155,809). With recall disabled, the same
Session reprocessed 6%. Recall placement was the whole difference.

This applies this ADR's "parts that change least come first" rule; it does not overturn it. Parts 3 and 4 change with
almost every turn, so they belong beside part 6, not in the prefix that parts 1, 2 and 5 keep stable. Moving them also
puts the Facts most specific to the current question next to it, instead of in the middle of the prompt.

The part 5 budget rule is unchanged: part 5 uses the caps of parts 1 to 4 and 6, not their actual sizes, so its start
does not move when those parts change size.

## Amendment: Connector tools (ADR 0021)

ADR 0021 gives the sparring model the tools of the user's Connectors. The rejection of a memory tool stands: Recall
is still pre-injected. A Connector's result is a tool result in the conversation, stored with the Session, and it
stays in part 5 for later turns.

## Amendment: the calendar block (ADR 0023)

ADR 0023 adds a calendar block to the first current Message, after the time line and before part 3. It has its own
cap, `context.calendar`, which part 5 gives up like the caps of parts 1 to 4 and 6. The System Framing cap is 900, and 950 with the outside-content line of ADR 0021.
