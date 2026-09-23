# Context Assembly is a pure domain function with a fixed contract

## Context

- Small models call memory tools unreliably, and less as sessions grow.
- Models defend views framed as their own earlier judgments.
- Restating the resolved intent every turn reduces multi-turn degradation.
- Constraints dropped from a summary raise violations from 0% to 38%.
- Inference engines reuse a cached prompt prefix up to the first changed token.

## Decision

A domain `ContextAssembler` builds each prompt from seven parts, in this order. Window size is set per machine; the v0 default is 8k.

| # | Part | Presence | Budget at 8k |
|---|---|---|---|
| 1 | System framing | always | 600 |
| 2 | Preferences, newest first | always | 500 |
| 3 | Active Thread and its Lexicon | when a Thread is active | 600 |
| 4 | Recalled prior conclusions | after recall fires | 600 |
| 5 | Verbatim turns | always, at least 4 | about 4,000 |
| 6 | Session state | always | 500 |
| 7 | Current Utterance | always, never truncated | as needed |

1,000 tokens are reserved for the reply.

- **Order.** Parts that change least come first, so a normal turn processes only the previous reply, parts 6 and 7. Old turns drop in blocks of several.
- **Recall.** Before each reply, the Utterance embedding is compared with each Thread embedding; the closest Thread above a threshold is active, and the extraction pass can correct it for the next turn. Recall fires at session start and on a topic shift: the active Thread changes, or Utterance similarity to session state falls below a threshold. It searches Statements and Consolidation summaries, scored by embedding similarity and age.
- **Presentation.** The model sees neutral records: `2026-08-14 · asserted · <Statement>`. Only currently valid Facts, no confidence score, no "you concluded". Suppressed Facts never enter. When recall fires, the assistant names what it recalled to the user once, with its date, so the user can correct it.
- **Session state.** Fields: intent, constraints, decisions, open questions. Updated after each reply is sent. User constraints are copied verbatim. When the extraction pass finds that the user retracted a constraint, it removes the constraint, and the next reply names the removal so the user can correct it.
- **Session end.** A session closes after 30 minutes without an Utterance, or when the user closes it. At close, a decision the user stated in one Utterance becomes an `asserted` Fact from that Utterance. A decision that emerged across Utterances becomes an `inferred` Fact.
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
- Window size, budgets, the Thread and topic-shift thresholds, and the recall age weight are tuned from measurements.
- Backstory is absent unless recall finds it. If sessions show the assistant missing Backstory that matters everywhere, we open part 2 again.
