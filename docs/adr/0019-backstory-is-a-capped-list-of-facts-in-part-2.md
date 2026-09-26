# Backstory is a capped list of Facts in part 2

## Context

- Before this decision, no Fact about who the user is entered a turn unless Recall found it (ADR 0012). A Fact that
  matters in every conversation, such as a health condition, reached the reply only when its Statement matched the
  words of the current Recall query.
- ChatGPT, Claude, Gemini and Copilot keep an account of the user in the prompt at all times. Letta keeps core memory
  blocks in context at all times. A therapist reads a case formulation before each session.
- In those systems the account is usually text that a model writes. A model-written text can carry an Inference that is
  in no Fact (ADR 0008). An erased Fact can stay in a text derived from it (ADR 0001).
- Part 2 (Preferences) is in the system message of every reply. It cuts at its cap, newest first. Recall left out every
  current Preference, also the ones the cap cut, so a Preference past the cap reached no turn.
- The inference engine reuses a cached prompt prefix up to the first changed token (ADR 0012).

## Decision

Backstory is a second list in part 2, after the Preferences, with its own cap. Extraction marks a Statement as
Backstory. A Backstory Fact holds outside any Thread. Only current Facts with provenance `asserted` or `confirmed`
enter. The list uses the same template as the other lists, `date · provenance · statement`, newest first. Recall leaves
out only the Preferences and the Backstory that part 2 shows. A Fact that its cap cuts can still be recalled.

## Why

- Every reply sees the Facts that matter in every Session. The model does not have to find them.
- A template renders Facts only, so no Inference enters through the list and no model call is needed (ADR 0008).
- Erase deletes the Fact row. The next prompt does not show it, because no derived text holds it (ADR 0001).
- Supersede and Correct already reach the Facts that part 2 shows, because Extraction knows them.
- The list changes only when Extraction writes a Backstory Fact, so the cached prefix stays the same between writes.
- A Fact past a cap enters through Recall when it matches, so no Fact leaves the prompt without a way back.

## Considered options

- **A Consolidation-written account of the user.** Rejected. It can carry an Inference that is in no Fact, and each
  Erase must write it again. Open again if the list becomes too long to be useful.
- **Backstory marked by a later pass or by a rule.** Rejected. A later pass decides which Facts matter outside the
  conversation, and that decision is an Inference. No rule exists: every other Fact gets a Thread.
- **`inferred` Facts in the list.** Rejected. An Inference shown in every turn is asserted about the user by repetition.
- **Backstory in the System Framing.** Rejected. The System Framing holds no value that changes between turns (ADR 0018).
- **One shared cap for Preferences and Backstory.** Rejected. A long Backstory would push out the Preferences.
- **Preferences and Backstory never cut, like constraints in part 6.** Rejected. An unbounded list moves the start of
  part 5 and loses the cached prefix.

## Consequences

- The v0 Backstory cap is 600 tokens. Part 5 gives up the same amount.
- Extraction returns a `backstory` flag for each Statement. A Statement that is a Preference is not Backstory.
- Extraction reads every Fact that part 2 shows as a known Fact. The prompt of each Extraction grows with the list.
- The System Framing names the lists that hold records. The Backstory header tells the model to use the list and not to
  recite it.
- A Thread summary is not made from Backstory Facts, because they have no Thread.
- When Suppress exists, the Backstory query must leave out suppressed Facts.
- `context.parts.backstory` switches the list off, so the evaluations can compare a run without it.
- Relations, Patterns and the Notebook rendering of Backstory are not part of this decision.
