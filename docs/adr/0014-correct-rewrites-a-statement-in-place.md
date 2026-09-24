# Correct rewrites a Statement in place

## Context

- Dictation mishears words, for example a company name. The extraction pass copies the misheard word into the Statement.
- Supersede closes the validity interval of a Fact and keeps it in history (ADR 0001). History then says that the misheard version was true for a time. It was never true.
- The Read-back in Onboarding shows the user many Statements at once. Corrections are frequent there. If each one is a Supersede, a new user starts with many closed Facts in the store.
- The fact store has a validity interval. It has no second time axis for when a record was fixed.
- A Statement is written once, at extraction, from one Message (threat model item 17).

## Decision

Correct is a separate verb. It replaces the text of a Statement that misrepresents its Message. The validity interval does not change. The backend rebuilds the full-text entry and the embedding of the Fact. The old Statement text is not kept. The Message that the Fact came from and the Message that corrects it both stay verbatim, and the Audit Export pairs the corrected Statement with both.

Correct applies only when the user says that a Statement is wrong about what they said, for example in reply to a Read-back. The extraction pass treats every other change as a Supersede. Correct is available in every Session.

## Why

- A misheard word is an error in the record, not a change in the user's life. Supersede would put a false Fact in the user's history.
- The two verbatim Messages show what was misheard and what the user corrected. The old Statement adds nothing to that.
- A wrong Supersede loses nothing. A wrong Correct removes a real change from history. When the extraction pass cannot tell the two apart, it takes the choice that loses nothing.

## Considered options

- **Supersede for corrections.** Rejected. It records a misheard version as a past truth, and it fills recall and the Audit Export with closed Facts from the first Session.
- **Keep the old Statement as a corrected version, hidden from recall.** Rejected. It needs a second time axis in the store for text that the two Messages already preserve.

## Consequences

- The Statement rule changes: a Statement is written at extraction and may be rewritten by Correct. A Correct may use the correcting Message, but only to replace the wording the user said was wrong. Threat model item 17 states this.
- The Audit Export pairs a Statement with one or more Messages.
- The extraction pass must classify a change as Correct or Supersede. Add examples of both to the evaluation set of ADR 0012.
