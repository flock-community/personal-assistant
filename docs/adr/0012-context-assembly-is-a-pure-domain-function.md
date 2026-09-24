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

## Amendment: inputs, turn window and long input (PER-45)

- **Inputs.** The assembler takes each part already selected. The application service calls `RecallQuery` and `SessionStateStore` and passes their results in. The assembler also takes the `TokenCounter` and the budgets as arguments, so the same inputs always give the same prompt. The caller loads the System Framing and appends the Onboarding instructions to it.
- **Token count.** The first `TokenCounter` estimates 3.5 characters per token. It overcounts English, which keeps the prompt inside the window. An exact counter for each engine can replace it without changing the assembler.
- **Chat messages.** Parts 1–4 are the system message. Chat templates reject a system message after the first turn. Part 6 is therefore a labelled block at the start of the first current Message. This keeps the order 5, 6, 7 and keeps parts 1–5 cached.
- **Turn window.** Part 5 may only start at a Message index that is a multiple of the drop block (default 8), counted from the start of the Session. The assembler picks the earliest such index where the rest fits. The start therefore moves in blocks without stored state, and the cached prefix survives several turns. A turn is one Message. The minimum of 8 turns keeps recent turns past the block start only when they fit. A Message that does not fit in part 5 leaves it like any other turn.
- **Part 5 budget.** Part 5 gets the window minus the reply reserve, the caps of parts 1–4 and 6, and the size of part 7. It uses the caps rather than the actual sizes, so the start of part 5 does not move when those parts change size.
- **Long input.** Onboarding invites long monologues, so a current input larger than part 7's limit is processed, not refused. The limit is the window minus the reply reserve, the caps, and a part 5 floor (default 1,500), so the input never arrives without recent turns. Over the limit, the input is split into chunks (default 2,000 tokens) at paragraph ends, then sentence ends. The last chunks that fit are part 7. In part 5, the turns before the input keep the part 5 floor, and the earlier chunks that fit the rest of part 5 follow them as user turns. Part 7 leaves less than one chunk of its limit unused, so an earlier chunk reaches part 5 only when the turns before the input use less than the floor. Before the reply, the extraction pass runs over the earlier chunks in order. Each pass sees the session state so far, the previous chunk verbatim, and its position in the input. The user gets one reply, after the whole input.
- **Session language.** Session state also holds the language of the Session. The user's usual language is a Preference (part 2). A Session can be in another language, so part 6 names the one in use.
- **Configuration.** Window, reply reserve, caps, minimum turns, drop block, part 5 floor and chunk size are `context.*` values in `application.properties`. The backend refuses to start when part 7's limit is not positive or a chunk does not fit in it.
