# Context Assembly is a pure domain function with a fixed contract

## Context

- Small models call memory tools unreliably, and less as sessions grow.
- Models defend views framed as their own earlier judgments.
- Restating the resolved intent every turn reduces multi-turn degradation.
- Constraints dropped from a summary raise violations from 0% to 38%.
- Inference engines reuse a cached prompt prefix up to the first changed token.

## Decision

A domain `ContextAssembler` builds each prompt from seven parts, in this order. Window size is a configuration value. Set it to the largest window the model and the machine run at usable speed. The v0 default is 16k. Parts 1–4 and 6 have fixed caps. Part 5 gets the remainder of the window.

| # | Part | Presence | Budget at 16k |
|---|---|---|---|
| 1 | System framing | always | 800 |
| 2 | Preferences, newest first | always | 800 |
| 3 | Active Thread and its Lexicon | when a Thread is active | 800 |
| 4 | Recalled prior conclusions | after recall fires | 1,200 |
| 5 | Verbatim turns | always, at least 8 | the remainder, about 9,500 |
| 6 | Session state | always | 800 |
| 7 | Current Message | always, never truncated | as needed |

2,000 tokens are reserved for the reply. On a machine that runs only 8k, set smaller caps. Part 5 then holds about 4,000 tokens. On a machine that runs 32k, part 5 holds about 24,000 tokens.

- **Order.** Parts that change least come first, so a normal turn processes only the previous reply, parts 6 and 7.
- **Turn window.** Part 5 keeps as many recent turns as its budget holds, and never fewer than 8. The minimum is a configuration value. When the budget is full, the oldest turns leave the prompt in blocks of several. The assistant does not summarize a dropped turn. Its content survives only through session state, which the extraction pass updated after each reply. The turn itself stays in the store.
- **Recall.** Before each reply, the Message embedding is compared with each Thread embedding; the closest Thread above a threshold is active, and the extraction pass can correct it for the next turn. Recall fires at session start and on a topic shift: the active Thread changes, or Message similarity to session state falls below a threshold. It searches Statements, Consolidation summaries, and the Messages of the current session that have left part 5. It scores results by embedding similarity and age.
- **Presentation.** The model sees neutral records: `2026-08-14 · asserted · <Statement>`. Only currently valid Facts, no confidence score, no "you concluded". Suppressed Facts never enter. When recall fires, the assistant names what it recalled to the user once, with its date, so the user can correct it.
- **Session state.** Fields: intent, constraints, decisions, open questions. Updated after each reply is sent. User constraints are copied verbatim. When the extraction pass finds that the user retracted a constraint, it removes the constraint, and the next reply names the removal so the user can correct it.
- **Session end.** After 30 minutes without a Message from the user, and again when the user closes the session, the backend computes its close-time Facts: a decision the user stated in one Message becomes an `asserted` Fact from that Message, and a decision that emerged across Messages becomes an `inferred` Fact. The 30 minutes do not close the session; only the user closes it (ADR 0011). Each computation replaces the close-time Facts of the one before.
- **Ports.** `RecallQuery`, `SessionStateStore`, `TokenCounter`, `ModelGateway` (ADR 0002).

## Why

- Pre-injection does not depend on the model choosing to recall.
- Neutral records let the model revise a past conclusion.
- A session-state schema makes what survives explicit and reviewable.
- A pure function is testable: same store and session, same prompt.

## Considered options

- **Memory tool, alone or beside pre-injection.** Rejected. Called unreliably at our model size. Open again if recorded sessions show missed recalls.
- **Free-form summary.** Rejected. Drops constraints silently.
- **Consolidate only on overflow.** Rejected. Session state lags.
- **Silent recall.** Rejected. The user cannot see or correct it.
- **Framework history management.** Rejected. It makes these decisions for us. Where a framework needs a memory interface, we implement it over our store.

## Consequences

- Anything that must survive a session needs a session-state field.
- Extraction adds one model call per turn. A fast user reply waits for it.
- Extraction errors are silent and persist for the session. Before v0 ships, build an evaluation set of recorded sessions with the expected session state. Check that each stored constraint still matches the Message it came from.
- Window size, budgets, the Thread and topic-shift thresholds, and the recall age weight are tuned from measurements.
- Backstory is absent unless recall finds it. If sessions show the assistant missing Backstory that matters everywhere, we open part 2 again.
