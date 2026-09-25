# Context Assembly

This spec defines how the backend builds the model input for each turn. The decision behind it, and the options it
rejects, are in ADR 0012.

## Parts

Every prompt has seven parts, in this order.

| # | Part                          | Presence                         | Budget at 16k              |
|---|-------------------------------|----------------------------------|----------------------------|
| 1 | System framing                | always                           | 800                        |
| 2 | Preferences, newest first     | always                           | 800                        |
| 3 | Matching Threads and Lexicon  | when a Thread matches            | 800                        |
| 4 | Recalled prior conclusions    | when recall finds Facts          | 1,200                      |
| 5 | Verbatim turns                | always                           | the remainder, about 9,500 |
| 6 | Session state                 | always                           | 800                        |
| 7 | Current Message               | always, in chunks over its limit | up to its limit            |

Parts that change least come first, so a normal turn processes only the previous reply, parts 6 and 7.

## Window and budgets

The window is a configuration value. Set it to the largest window the model and the machine run at usable speed. The v0
default is 16k, of which 2,000 tokens are reserved for the reply.

Parts 1 to 4 and 6 have fixed caps. Part 5 gets the window minus the reply reserve, minus those caps, minus the size of
part 7. It uses the caps rather than the actual sizes of parts 1 to 4 and 6, so the start of part 5 does not move when
those parts change size.

On a machine that runs only 8k, set smaller caps. On a machine that runs 32k, part 5 holds about 25,000 tokens.

## Chat messages

Parts 1 to 4 are the system message. Chat templates reject a system message after the first turn, so part 6 is a
labelled block at the start of the first current Message. This keeps the order 5, 6, 7 and keeps parts 1 to 5 cached.

## Open page

A message sent while the Notebook or an Audit page is open starts a new Session, and the batch names that page. Every
reply in that Session is given the page, rendered again from the store for that reply, as the last block of the system
message, after part 4. The Session stores which page it was, never its text, so an Erase or Correct shows in the next reply. An Audit
page shows superseded and inferred Facts, and the reply sees them as they appear on the page.

The page has its own cap (default 1,500), and lines past the cap are left out. A Session with a page takes the cap from
part 5. A Session without one reserves nothing, so the turn window stays the same across all turns of a Session.

## Turn window

Part 5 may only start at a Message index that is a multiple of the drop block (default 8), counted from the start of the
Session. The assembler picks the earliest such index where the rest fits. The start therefore moves in blocks without
stored state, and the cached prefix survives several turns.

A turn is one Message. Past the block start, part 5 keeps recent turns up to the minimum of 8 when they fit. A Message
that does not fit in part 5 leaves it like any other turn.

The assistant does not summarize a dropped turn. Its content survives only through session state, which Extraction
updated after each reply, and through the Statements extracted from it. The turn itself stays in the store.

## Long input

Onboarding invites long monologues, so a current input larger than part 7's limit is processed, not refused. The limit
is the window minus the reply reserve, the caps, and a part 5 floor (default 1,500), so the input never arrives without
recent turns.

Over the limit, the input is split into chunks (default 2,000 tokens) at paragraph ends, then sentence ends. The last
chunks that fit are part 7. In part 5, the turns before the input keep the part 5 floor, and the earlier chunks that fit
the rest of part 5 follow them as user turns. Part 7 leaves less than one chunk of its limit unused, so an earlier chunk
reaches part 5 only when the turns before the input use less than the floor.

The user gets one reply, after the whole input. After the reply, Extraction runs once for each chunk, in order. Each
run follows the reply in the same conversation and carries one chunk and its position in the input (ADR 0015).

## Recall

Recall fires before every reply (ADR 0015). The backend runs it; the model does not choose what to search.

- **Search text.** The current batch and the user's Messages in part 5. The assistant's replies are left out. The part 5
  turns are computed first; they do not depend on what Recall returns.
- **Search target.** All currently valid Statements, across all Threads. v0 scores by full-text match, every word
  weighted the same. Embedding similarity can replace the score later.
- **Left out.** Facts that part 2 or part 3 already show, and Facts whose source Message is in part 5 or in the current
  batch: the model reads that Message verbatim. The rule matches Message ids, so a Fact from another Session is never
  left out.
- **Matching Threads.** The Threads that hold the highest-scoring Facts, and the Thread of the Session's last
  Extraction. Part 3 shows each matching Thread's Thread summary, or its name until Consolidation writes summaries, and
  the Lexicon of the Thread of the last Extraction only.
- **Balance.** The part 3 and part 4 caps and a minimum score, all configuration.

Recall does not search the Messages that have left part 5, and does not weight by age. Both are later decisions.

## Presentation

The model sees neutral records: `2026-08-14 · asserted · <Statement>`. Only currently valid Facts, no confidence score,
no "you concluded". Suppressed Facts never enter. The reply names a recalled Fact once in a Session, with its date, the
first time it enters part 4, so the user can correct it.

## Session state

Fields: intent, language, constraints, decisions, open questions. Extraction updates them after each reply (ADR 0015).

User constraints are copied verbatim. When Extraction finds that the user retracted a constraint, it removes
the constraint, and the next reply names the removal so the user can correct it.

The user's usual language is a Preference (part 2). A Session can be in another language, so part 6 names the one in
use.

## Session end

After 30 minutes without a Message from the user, and again when the user closes the session, the backend computes its
close-time Facts: a decision the user stated in one Message becomes an `asserted` Fact from that Message, and a decision
that emerged across Messages becomes an `inferred` Fact. The 30 minutes do not close the session; only the user closes
it (ADR 0011). Each computation replaces the close-time Facts of the one before.

## Inputs

The assembler takes each part already selected. The application service calls `RecallQuery` and `SessionStateStore` and
passes their results in, and calls `ModelGateway` (ADR 0002) with the result. The assembler also takes the
`TokenCounter` and the budgets as arguments, so the same inputs always give the same prompt.

The caller loads the System Framing and appends the Onboarding instructions to it.

The first `TokenCounter` estimates 3.5 characters per token. It overcounts English, which keeps the prompt inside the
window. An exact counter for each engine can replace it without changing the assembler.

## Configuration

Window, reply reserve, caps, minimum turns, drop block, part 5 floor and chunk size are `context.*` values in
`application.yml`. The backend refuses to start when part 7's limit is not positive or a chunk does not fit in
it.
