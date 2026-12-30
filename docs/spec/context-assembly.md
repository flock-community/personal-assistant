# Context Assembly

This spec defines how the backend builds the model input for each turn. The decision behind it, and the options it
rejects, are in ADR 0012.

## Parts

Every prompt has seven parts, in this order.

| # | Part                          | Presence                         | Budget at 16k              |
|---|-------------------------------|----------------------------------|----------------------------|
| 1 | System framing                | always                           | 950                        |
| 2 | Preferences, then Backstory   | always                           | 800, then 600              |
| 3 | Matching Threads and Lexicon  | when a Thread matches            | 800                        |
| 4 | Recalled prior conclusions    | when recall finds Facts          | 1,200                      |
| 5 | Verbatim turns                | always                           | the remainder, about 8,400 |
| 6 | Session state                 | always                           | 800                        |
| 7 | Current Message               | always, in chunks over its limit | up to its limit            |

Parts that change least come first, so a normal turn processes only the previous reply, parts 6 and 7.

The calendar block (ADR 0023) is not a part. It sits in part 7 with the time line and has a cap of 400. With no calendar
configured, part 5 keeps those 400 tokens.

## Window and budgets

The window is a configuration value. Set it to the largest window the model and the machine run at usable speed. The v0
default is 16k, of which 2,000 tokens are reserved for the reply.

Parts 1 to 4 and 6 have fixed caps. Part 5 gets the window minus the reply reserve, minus those caps, minus the size of
part 7. It uses the caps rather than the actual sizes of parts 1 to 4 and 6, so the start of part 5 does not move when
those parts change size. The one exception is part 6 over its cap (see Session state): part 5 then also gives up the
tokens part 6 uses beyond its cap, so the prompt stays inside the window.

On a machine that runs only 8k, set smaller caps. On a machine that runs 32k, part 5 holds about 23,900 tokens.

## Chat messages

Parts 1 and 2 are the system message. Chat templates reject a system message after the first turn, so parts 3, 4 and 6
are labelled blocks at the start of the first current Message, not part of the system message (ADR 0012 amendment,
PER-74). The order there is the time line, then the calendar block, then part 3, then part 4, then part 6, then the
user's text. This keeps
parts 1, 2 and 5 cached across a turn where only those blocks change.

The current time is the first of those lines, such as `Current time: 2026-09-24 16:40 (Europe/Athens)`. Part 1 holds
no time, so it does not change between turns (ADR 0018). The time line has no cap. It is under 20 tokens.

When a calendar address is configured, the calendar block follows the time line: one line per event of the next
`calendar.days` days, such as `2026-10-26 Mon 09:30 · Standup · Zoom`, between `<calendar>` and `</calendar>` markers.
It holds at most 20 events and `context.calendar` tokens (ADR 0023). A stored Message does not hold it.

A current Message the user sent with braindump mode on starts with the line `Braindump mode: on` (PER-70). The line is
only in part 7. Part 5 shows the stored Message without it, like the time line.

## Preferences and Backstory

Part 2 holds two lists: the Preferences, then the Backstory (ADR 0019). Each list is newest first and has its own cap.
A list keeps its Facts in order until the first one that does not fit. Backstory holds only current Facts with provenance
`asserted` or `confirmed`. The Backstory header tells the model to use the list and not to recite it.

A Fact that its cap cuts is not shown, and Recall can find it like any other Fact.

## Turn window

Part 5 may only start at a Message index that is a multiple of the drop block (default 8), counted from the start of the
Session. The assembler picks the earliest such index where the rest fits. The start therefore moves in blocks without
stored state, and the cached prefix survives several turns.

A turn is one Message. Past the block start, part 5 keeps recent turns up to the minimum of 8 when they fit. A Message
that does not fit in part 5 leaves it like any other turn.

The assistant does not summarize a dropped turn. Its content survives only through session state, which Extraction
updated after each reply, and through the Statements extracted from it. The turn itself stays in the store.

## Connector exchanges

A Lookup result is stored with the Session (ADR 0021). Part 5 holds each exchange before the reply it led to, as the
call the model made and the result that answered it, in the form chat templates give a tool call and a tool message.
Exchanges count against part 5 by the tokens of their result, and they leave part 5 with their reply: the window never
starts on an exchange or between an exchange and its reply. When the aligned start falls on an exchange, the window
starts after the reply. The start of the Session is not such a start: a mail the user attached with Discuss in chat
hangs on the first Message (ADR 0058), and it stays while part 5 holds the whole Session.

A stored result is cut to `context.connector-result` tokens (default 1,500), with a note where it was cut. The model
reads the whole result in the turn that made the call.

Recall does not search exchanges, and Extraction does not read them: the Extraction prompt is built from the context
without them. What the reply says about a result can still become a Fact, because the reply is part of the Extraction
input. A Context that holds an exchange with Connector content
makes the next turn tainted (ADR 0020 amendment). Erase of the Disclosure blanks the result, and the Context then holds
no Connector content for that call.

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

- **Search text.** Two queries, each searched by keyword and by vector: the current batch, and the last
  `context.recall.window-turns` user turns of part 5 before the batch (default 4). The assistant's replies are left
  out, and so are turns older than the window. The part 5 turns are computed first; they do not depend on what Recall
  returns. The four ranked lists are merged by RRF in the order batch keyword, batch vector, window keyword, window
  vector, so ties favour the batch (ADR 0015 amendment). The vector query embeds the batch, and the window, each on
  its own.
- **Search target.** All currently valid Statements, across all Threads. A keyword match scores by full-text match,
  every word weighted the same, on the Statement and on its Dutch and English stems, so another inflection of a word
  matches too (ADR 0062); a vector match scores by cosine distance (ADR 0017).
- **Left out.** Facts that part 2 or part 3 already show (not the ones their caps cut), and Facts whose source Message is in part 5 or in the current
  batch: the model reads that Message verbatim. The rule matches Message ids, so a Fact from another Session is never
  left out.
- **Matching Threads.** The Threads that hold the highest-scoring matches, chosen for part 4 or not, and the Thread of
  the Session's last Extraction. Part 3 shows each matching Thread's Thread summary, or its name until Consolidation
  writes summaries, and the Lexicon of the Thread of the last Extraction only.
- **Choice.** Before the reply the model picks, from the `context.recall.candidates` (default 20) best Facts and every
  match, the Facts the reply needs, in one short call. Part 4 gets those and the other Facts of each person they are
  about, or nothing when it picks none. When the call fails or takes over 5 seconds, part 4 gets every match (ADR 0094).
  `context.recall.choose` switches it off.
- **Balance.** The part 3 and part 4 caps, a minimum score and the window size, all configuration. Every list shares
  the same cap and minimum score for now.

Recall does not search the Messages that have left part 5. A subject named only in a part 5 turn older than the
window is no longer found by keyword (ADR 0015 amendment). Recall does not weight by age within a query; that is a
later decision.

Recall runs with `context.recall.min-score` at 0.0 and `limit` at 50. A sweep on a 43-Fact synthetic evaluation corpus
(PER-73) favoured min-score 2 with limit 15, and min-score 2 was approved. That approval is now withdrawn, and no
absolute bm25 score floor will be applied. PER-88 (the `toFtsMatchQuery` fix, which drops stopwords and stops
punctuation from folding into phrases) removed the floor's only purpose: Abstention scores identically at min-score 2
and at 0.0 once that fix lands (6/8, up from 2/8 before it). A floor also remains wrong in kind for a store that starts
empty: idf is exactly `ln(1) = 0` on a store as small as two Facts, so any floor above 0 makes keyword search return
nothing during a new user's first sessions — a production defect, not a test artefact. Seven tests against stores of
one to three Facts already failed with min-score 2 set. PER-79 (the Dutch and English stems, ADR 0062) changed every
bm25 score; with no floor applied, it needed no new sweep, only its own evaluation row.

## Presentation

The model sees neutral records: `2026-08-14 · asserted · <Statement>`. Only currently valid Facts, no confidence score,
no "you concluded". Suppressed Facts never enter. The reply uses a recalled Fact without saying where it came from,
and names its date only if the user asks how it knows. The client shows every recalled Fact beside the reply with its
date, whether or not the reply names it, so the user can still correct it (ADR 0015 amendment, PER-102).

## Session state

Fields: intent, language, constraints, decisions, open questions. Extraction updates them after each reply (ADR 0015).

User constraints are copied verbatim. The backend keeps a new constraint only when the Message it came from contains
its text, ignoring case, spacing and a final full stop. A constraint leaves the session state only when Extraction names
it as retracted by the user. The next reply then sees it in a list of constraints the user took back, and names the
removal so the user can correct it.

Decisions and open questions are sentences Extraction writes. Each Extraction returns the whole list, which replaces the
previous one.

In Onboarding, part 6 also lists the current Statements extracted from the Session's Messages, for the Read-back
(`onboarding.md`). The backend reads them from the store for each reply. Extraction does not write them.

### Cap

Constraints must not be dropped silently, so part 6 does not cut them at its cap:

- The intent, the language, the constraints and the constraints the user took back are always in part 6, also when they
  pass the cap.
- The Onboarding Statements are also always in part 6. A Statement left out of the Read-back cannot be corrected.
- Decisions, then open questions, fill what the cap leaves, in order. The first line that does not fit ends part 6.
- When the lines that are always present pass the cap, part 5 gives up the excess (see Window and budgets). The start
  of part 5 then moves for that turn, and the cached prefix is lost from that point.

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

The caller loads the System Framing and appends the Onboarding instructions to it in the Onboarding Session, and the
braindump instructions in every other Session. With both, the framing is over its cap.

The first `TokenCounter` estimates 3.5 characters per token. It overcounts English, which keeps the prompt inside the
window. An exact counter for each engine can replace it without changing the assembler.

## Configuration

Window, reply reserve, caps (the Backstory cap is `context.backstory`, the calendar block cap `context.calendar`), minimum turns, drop block, part 5 floor, chunk size and the cap on a stored Connector result (`context.connector-result`) are `[context]` values in
the backend's configuration (`config.example.toml`). The location in the System Framing and the time zone of the time line are `place.location` and
`place.zone` (ADR 0018). The backend refuses to start when part 7's limit is not positive or a chunk does not fit in
it.
