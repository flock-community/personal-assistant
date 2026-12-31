# Recall evaluation results

One row per search and setting for each full run of `make eval-recall` (`./gradlew evalRecall` before the Rust port). A cell is cases passed / cases, over
all cases of the kind, then in parentheses the mean and the max number of unexpected Facts ranked above the
expected ones, e.g. "2/8 (5.9, max 15)": for a case whose expected Facts did not all reach part 4, and for
Abstention, that is everything in part 4. The max is over the same cases as the mean; a mean hides one bad
case, a max cannot.
Compare rows with the same cases: when recall-cases.json changes, the totals change with it.

| Date | Commit | Search | Limit | Min score | Max distance | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-09-25 | 4ead9a3 | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 2/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | - | 28/43 (7.0) |
| 2026-09-25 | 85faa53 | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 2/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | 1/1 (0.0) | 29/44 (6.9) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 0.0 | - | 6/7 (7.7) | 5/6 (5.7) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (18.5) | 6/6 (1.7) | 2/6 (11.2) | - | 32/43 (7.0) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 0 | - | 5/7 (4.3) | 5/6 (3.0) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (11.7) | 6/6 (1.7) | 2/6 (7.5) | - | 31/43 (4.7) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 1 | - | 6/7 (5.7) | 5/6 (1.0) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (10.8) | 6/6 (1.7) | 2/6 (6.5) | - | 32/43 (4.3) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 2 | - | 5/7 (2.6) | 5/6 (0.8) | 6/6 (3.0) | 6/6 (1.5) | 2/6 (2.8) | 6/6 (1.7) | 1/6 (5.0) | - | 31/43 (2.5) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 50 | 3 | - | 5/7 (0.9) | 3/6 (0.7) | 5/6 (1.8) | 4/6 (1.2) | 3/6 (1.3) | 6/6 (1.7) | 0/6 (2.7) | - | 26/43 (1.4) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 1 | - | 5/7 (4.3) | 5/6 (1.0) | 6/6 (3.0) | 6/6 (1.5) | 1/6 (10.3) | 6/6 (1.7) | 2/6 (6.5) | - | 31/43 (4.0) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 2 | - | 5/7 (2.6) | 5/6 (0.8) | 6/6 (3.0) | 6/6 (1.5) | 2/6 (2.8) | 6/6 (1.7) | 1/6 (5.0) | - | 31/43 (2.5) |
| 2026-09-25 | fdf5cf0-dirty | keyword | 15 | 3 | - | 5/7 (0.9) | 3/6 (0.7) | 5/6 (1.8) | 4/6 (1.2) | 3/6 (1.3) | 6/6 (1.7) | 0/6 (2.7) | - | 26/43 (1.4) |
| 2026-09-25 | d6b9212-dirty | keyword | 50 | 0 | - | 12/13 (7.5) | 5/6 (5.7) | 6/6 (3.0) | 6/6 (1.5) | 1/8 (23.6) | 6/6 (1.7) | 2/6 (11.2) | - | 38/51 (8.3) |
| 2026-09-25 | d6b9212-dirty | keyword | 15 | 2 | - | 10/13 (4.5) | 5/6 (0.8) | 6/6 (3.0) | 6/6 (1.5) | 2/8 (5.9) | 6/6 (1.7) | 1/6 (5.0) | - | 36/51 (3.5) |
| 2026-09-25 | 8639d79-dirty | keyword | 50 | 0.0 | - | 15/16 (7.1, max 36) | 5/6 (6.7, max 30) | 6/6 (4.0, max 13) | 6/6 (2.5, max 6) | 0/8 (24.6, max 40) | 6/6 (2.7, max 4) | 2/6 (12.2, max 32) | 1/1 (1.0, max 1) | 41/55 (8.7, max 40) |
| 2026-09-25 | 8639d79-dirty | keyword | 15 | 2 | - | 13/16 (4.6, max 14) | 5/6 (1.8, max 3) | 6/6 (4.0, max 13) | 6/6 (2.5, max 6) | 0/8 (6.9, max 16) | 6/6 (2.7, max 4) | 1/6 (6.0, max 12) | 1/1 (1.0, max 1) | 38/55 (4.2, max 16) |

Rows recorded between commits 4ead9a3 and 8639d79 above are wrong in kind, not merely not comparable with the rows
below: `RecallEvaluation.reached()` merged the part 2 Backstory list into the part 4 ranked list during that window,
so every rank and every unexpected-Facts count in those rows is inflated by part 2's size. Fixed in 8ffe66d.

Below (PER-83): `reached()` was split into `shown` (part 2 Backstory) and `recalled` (part 4), and recall-cases.json's
background Facts were relabelled Backstory by CONTEXT.md's definition. Recall excludes only Facts actually shown in
part 2, so relabelling a Fact Backstory changes what every case's `recalled` can contain. Rows below are not
comparable with the rows above.

| Date | Commit | Search | Limit | Min score | Max distance | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-09-25 | a7876fe-dirty | keyword | 50 | 0.0 | - | 15/16 (4.8, max 26) | 5/6 (4.7, max 23) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 1/8 (17.4, max 28) | 6/6 (1.3, max 3) | 2/6 (9.0, max 25) | 1/2 (10.5, max 21) | 42/56 (6.2, max 28) |
| 2026-09-25 | a7876fe-dirty | keyword | 15 | 2 | - | 13/16 (3.1, max 11) | 5/6 (0.8, max 2) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 2/8 (5.0, max 13) | 6/6 (1.3, max 3) | 1/6 (4.0, max 9) | 1/2 (1.5, max 3) | 40/56 (2.7, max 13) |
| 2026-09-25 | 8ffe66d-dirty | keyword | 15 | 2 | - | 13/16 (3.1, max 12) | 5/6 (0.8, max 2) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 2/8 (5.6, max 15) | 6/6 (0.8, max 2) | 1/6 (4.0, max 9) | 2/2 (1.5, max 3) | 41/56 (2.8, max 15) |
| 2026-09-25 | 8ffe66d-dirty | keyword | 50 | 0.0 | - | 15/16 (4.6, max 26) | 5/6 (4.7, max 23) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 1/8 (17.3, max 28) | 6/6 (1.8, max 4) | 2/6 (9.0, max 25) | 2/2 (10.5, max 21) | 43/56 (6.2, max 28) |

Below (PER-83): ABSTENTION now passes when part 4 holds at most 3 unexpected Facts (max per case, not mean),
rather than requiring part 4 empty. ADR 0015's window deliberately searches conversation turns, so a history
Abstention case's part 4 is never empty by construction; the old criterion was unreachable. Rows above and below
this line are not comparable on the Abstention column. This section also adds a Window limit column: it caps the
window lists' search candidates separately from Limit, which still bounds the batch lists and the fused result;
rows above ran with no window limit (window lists used the same cap as Limit).

| Date | Commit | Search | Limit | Min score | Max distance | Window limit | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-09-25 | 52e9576-dirty | keyword | 15 | 2 | - | 3 | 11/16 (2.7, max 11) | 5/6 (0.8, max 2) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 4/8 (3.6, max 7) | 6/6 (0.5, max 1) | 1/6 (4.0, max 9) | 2/2 (1.5, max 3) | 41/56 (2.3, max 11) |
| 2026-09-25 | 52e9576-dirty | keyword | 15 | 2 | - | 5 | 12/16 (2.9, max 11) | 5/6 (0.8, max 2) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 4/8 (4.0, max 9) | 6/6 (0.7, max 1) | 1/6 (4.0, max 9) | 2/2 (1.5, max 3) | 42/56 (2.4, max 11) |
| 2026-09-25 | 52e9576-dirty | keyword | 15 | 2 | - | 10 | 12/16 (3.0, max 12) | 5/6 (0.8, max 2) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 4/8 (5.1, max 13) | 6/6 (0.8, max 2) | 1/6 (4.0, max 9) | 2/2 (1.5, max 3) | 42/56 (2.7, max 13) |

None of the three satisfies the ticket's constraints: at window-limit 3, the electrician quote and Mila's room colour
Abstention cases still hold 6 and 7 unexpected Facts (bar: at most 3), and physio drops out of part 4 entirely (bar:
rank <= 3). At window-limit 5 and 10, physio reaches rank 5 (bar: rank <= 3), and both Abstention cases stay above 3
unexpected (7/9 at 5, 12/13 at 10). Most of the noise comes from the batch list, which window-limit does not touch.
`application.yml` is left without a `window-limit` override, so `RecallSettings.windowLimit` falls back to `limit`
(no behaviour change) pending that design decision.

Below (PER-88): the FTS match-query builder tokenizes on runs of letters/digits — unicode61's own indexing boundary —
instead of splitting on whitespace, so punctuation no longer folds into the phrase (`knee's,` no longer became the
adjacency phrase `knee s`, which matched nothing). It also drops a hardcoded English and Dutch stopword set, so a
shared function word (`the`, `for`, `did`, ...) no longer contributes bm25 score. A query left with no content word
returns null; `searchByKeyword` short-circuits to an empty list rather than run a MATCH that can only miss, and the
vector arm still runs.

Two ablations isolate which bug fix moved which case. The tokenizer fix alone, with stopword filtering left off,
reproduces `boiler budget` at rank 1 unchanged. Dropping only "the", with the tokenizer bug still present, reproduces
its drop to rank 2. `boiler budget` sits in a bm25 tie with background Fact `bg-ynab`: both share exactly one content
word ("budget") at identical statement length, so their scores are equal and the tie resolves by rowid, which
`bg-ynab` wins. Its pre-fix rank 1 came from the incidental shared word "the" — the noise this change removes, not
from any property distinguishing it from the Fact it ties with. The case therefore never demonstrated what its name
claims and needs rewriting.

Six named cases flip pass to fail at (limit 15, min-score 2) against the 41/56 row above, in three categories.
`wifi in the attic`, `trip to Vienna (monolingual)`, and the `savings` half of `affording the bathroom` were passing
only on the same stopword-overlap bug this change fixes; they fail at min-score 0.0 too, so no setting recovers them
— they were never real passes. `buying the rented cello` and `cello teacher changed` are min-score-floor artifacts:
both match on the single content word "cello", and bm25's length normalization now scores their statement just under
the floor once the stopword padding is gone; both recover at min-score 0.0. `half marathon training`'s `physio-limit`
case has no content-word overlap with its batch query at all and needs the vector arm, not a keyword fix. Net at the
shipped configuration (limit 50, min-score 0.0): 43/56 to 42/56, the single loss being that semantic case.

Abstention is identical at min-score 2 and at min-score 0.0 (6/8, mean 2.6, max 12), up from 2/8 before this change.
The query fix produced the entire gain; the score floor contributes nothing further.
| 2026-09-26 | b56af13-dirty | keyword | 15 | 2 | - |  | 11/16 (0.6, max 4) | 2/6 (0.7, max 2) | 6/6 (1.7, max 4) | 5/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 1/6 (1.5, max 4) | 2/2 (1.5, max 3) | 39/56 (1.1, max 12) |
| 2026-09-26 | b56af13-dirty | keyword | 15 | 2 | - | 3 | 11/16 (0.6, max 4) | 2/6 (0.7, max 2) | 6/6 (1.7, max 4) | 5/6 (1.2, max 5) | 7/8 (1.3, max 6) | 6/6 (0.0, max 0) | 1/6 (1.5, max 4) | 2/2 (1.5, max 3) | 40/56 (0.9, max 6) |
| 2026-09-26 | b56af13-dirty | keyword | 15 | 2 | - | 5 | 11/16 (0.6, max 4) | 2/6 (0.7, max 2) | 6/6 (1.7, max 4) | 5/6 (1.2, max 5) | 6/8 (1.5, max 6) | 6/6 (0.0, max 0) | 1/6 (1.5, max 4) | 2/2 (1.5, max 3) | 39/56 (1.0, max 6) |
| 2026-09-26 | b56af13-dirty | keyword | 15 | 2 | - | 10 | 11/16 (0.6, max 4) | 2/6 (0.7, max 2) | 6/6 (1.7, max 4) | 5/6 (1.2, max 5) | 6/8 (2.4, max 10) | 6/6 (0.0, max 0) | 1/6 (1.5, max 4) | 2/2 (1.5, max 3) | 39/56 (1.1, max 10) |
| 2026-09-26 | b56af13-dirty | keyword | 50 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 42/56 (1.1, max 12) |
| 2026-09-26 | b56af13-dirty | keyword | 15 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 42/56 (1.1, max 12) |
| 2026-09-26 | 689da93-dirty | keyword | 15 | 2 | - | 10 | 12/16 (3.0, max 12) | 5/6 (0.8, max 2) | 6/6 (2.3, max 8) | 6/6 (1.5, max 5) | 4/8 (5.1, max 13) | 6/6 (0.8, max 2) | 1/6 (4.0, max 9) | 2/2 (1.5, max 3) | 42/56 (2.7, max 13) |
| 2026-09-27 | 955b9d2 | keyword | 50 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 42/56 (1.1, max 12) |
| 2026-09-27 | 55c26a9 | keyword | 50 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 42/56 (1.1, max 12) |

The debt carried from PER-83 through PER-88 to PER-90 (Single fact's aggregate never named this case's own rank) is
closed by the row above: at the shipped configuration (limit 50, min-score 0.0, keyword), `knee exercises from physio
(weekend debrief)` reaches part 4 at rank 1 with 0 unexpected Facts above it, read off `build/reports/eval/recall.md`
for that run. The bar (rank <= 3, at most 2 unexpected above) is MET, with margin. Not to be confused with
`physio-limit`, the unrelated Multi-fact key inside `half marathon training`.

| 2026-09-27 | 55c26a9 | keyword | 3 | 0.0 | - |  | 10/16 (0.6, max 3) | 2/6 (0.7, max 2) | 3/6 (1.3, max 2) | 5/6 (0.8, max 3) | 8/8 (0.9, max 3) | 6/6 (0.0, max 0) | 0/6 (1.3, max 3) | 2/2 (1.5, max 3) | 36/56 (0.8, max 3) |
| 2026-09-27 | 55c26a9 | keyword | 5 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 5/6 (1.5, max 3) | 5/6 (1.2, max 5) | 6/8 (1.4, max 5) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 40/56 (0.9, max 5) |
| 2026-09-27 | 55c26a9 | keyword | 8 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.1, max 8) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 42/56 (1.1, max 8) |
| 2026-09-27 | 55c26a9 | keyword | 15 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 42/56 (1.1, max 12) |
| 2026-09-27 | 55c26a9 | keyword | 50 | 0.0 | - |  | 11/16 (0.6, max 4) | 3/6 (0.7, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 42/56 (1.1, max 12) |

The five rows above sweep `context.recall.limit` (3, 5, 8, 15, 50) at the shipped min-score 0.0 (PER-90). Limit 3 is the
only value that gets both history-carrying Abstention cases (electrician quote, Mila's room colour) to exactly 3
unexpected Facts each (the bar); it also drops Temporal to 3/6 (from 6/6 at limit >= 8), Multi-fact to 2/6, Single
fact to 10/16 and Cross-language to 0/6. Limits 5, 8, 15 and 50 all leave both cases over the bar (5, 8, 12 and 12
unexpected respectively for electrician quote; 5, 8, 8 and 8 for Mila's room colour). Limit 15 and limit 50 give
identical per-kind and per-case numbers across the whole set: on this corpus the fused list never exceeds 15
candidates for any case, so the earlier sweep that only compared 50 against 15 could not have found a smaller
effective k — the ticket's own note about this is confirmed here with 3, 5 and 8 added.

Below (PER-90): `context.recall.window-limit`, `RecallSettings.windowLimit` and the evaluation's Window limit column
are removed. Three sweeps (before and after the PER-88 query-builder fix, over {3, 5, 10}) found no value that helped
without hurting; the sweep above shows `context.recall.limit` is the lever that actually bounds part 4, so the
separate window cap added nothing worth keeping (ADR 0015 amendment updated). Rows below have no Window limit column.

Also below: `boiler budget`, `wifi in the attic`, `trip to Vienna (monolingual control)` and the `savings` half of
`affording the bathroom` are rewritten (`recall-cases.json`). The first now reaches rank 1 through a real
window-carried word ("boiler") instead of a bm25 tie with `bg-ynab` broken by rowid; an absolute-rank assertion is
still the wrong general test for "the window lifted it" (a tie can flip on any unrelated corpus change), so this
guard is asserted by "reached" only, same as any other Single-fact case — the rank-1 result now documented here is
read off the report, not asserted in code. The other three previously passed only on stopword overlap (`the`, `we`)
with zero real content-word match, and permanently failed after PER-88 removed that overlap; each now shares a real
content word with its expected Fact ("router", "vliegen", "savings").

| Date | Commit | Search | Limit | Min score | Max distance | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-09-27 | 55c26a9-dirty | keyword | 50 | 0.0 | - | 13/16 (0.5, max 4) | 4/6 (0.8, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 45/56 (1.1, max 12) |

Below (PER-79): an Inflection column, for eight cases whose question differs from the expected Statement only by
inflection (four Dutch, four English, each on a Statement already in the corpus). The first row is today's unicode61
keyword index, before stemming; the second is the stemmed index (Dutch and English Snowball stems in their own
columns, ADR 0062). Both rows are keyword only: no embedding model served on the machine that ran them. The rows are
the first ones the Rust evaluation wrote, over 64 cases, and do not compare with the rows above.

| Date | Commit | Search | Limit | Min score | Max distance | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Inflection | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-11-19 | ed45740 | keyword | 50 | 0 | - | 13/16 (0.5, max 4) | 4/6 (0.8, max 2) | 6/6 (1.7, max 4) | 6/6 (1.2, max 5) | 6/8 (2.6, max 12) | 6/6 (0.0, max 0) | 2/6 (1.5, max 4) | 2/2 (1.5, max 3) | 0/8 (0.1, max 1) | 45/64 (1.0, max 12) |
| 2026-11-19 | 8a7ecda | keyword | 50 | 0 | - | 13/16 (0.9, max 6) | 4/6 (0.8, max 3) | 6/6 (1.5, max 4) | 6/6 (0.8, max 5) | 6/8 (3.1, max 12) | 6/6 (0.0, max 0) | 2/6 (1.3, max 3) | 2/2 (1.5, max 3) | 8/8 (0.1, max 1) | 53/64 (1.1, max 12) |

The two rows above are unicode61 (ed45740) and the stemmed index (8a7ecda), on the shipped setting (limit 50,
min-score 0.0, keyword). Inflection goes from 0/8 to 8/8, each at rank 1 or 2. No case goes from pass to fail, and the
eleven that failed before fail the same way. The stems also lift expected Facts in cases that were not written for
them: `cello teacher changed` (rank 3 to 1), `sabbatical next year` (`leave-policy` now reaches part 4, rank 2, through "year" and
"years"; the case still fails on `start-date`), and four other ranks go up by one. The cost is
recall of loosely related Facts through a shared stem: `saxophone brand` 0 to 2 unexpected (still under the Abstention
bar of 3), `Mila's room colour` 8 to 10, `fence quote` 2 to 6, `eye test reminder` rank 1 to 3, and the mean over all
cases 1.0 to 1.1. With min-score 0.0 there is no floor to sweep again (PER-73, PER-90). Hybrid rows were not run:
no embedding model was served on the machine.
| 2026-11-28 | 68dda769 | keyword | 50 | 0 | - | 13/16 (0.9, max 6) | 4/6 (0.8, max 3) | 6/6 (1.5, max 4) | 6/6 (0.8, max 5) | 6/8 (3.1, max 12) | 6/6 (0.0, max 0) | 2/6 (1.3, max 3) | 2/2 (1.5, max 3) | 8/8 (0.1, max 1) | 53/64 (1.1, max 12) |
| 2026-11-28 | 68dda769 | keyword+vector | 50 | 0 | 0.55 | 15/16 (0.8, max 6) | 4/6 (1.3, max 3) | 6/6 (0.5, max 1) | 6/6 (0.3, max 2) | 6/8 (3.1, max 12) | 6/6 (0.0, max 0) | 3/6 (1.2, max 5) | 2/2 (1.5, max 3) | 8/8 (0.0, max 0) | 56/64 (1.0, max 12) |
Hybrid run with the embedding server on the CPU (`--device none`, 4 threads), next to Inkling 2 Mini: the vector
search adds three cases over keyword alone, one of them cross-language.
| 2026-12-29 | 004d80bf | keyword+vector | 50 | 0 | 0.45 | 14/16 (0.8, max 6) | 4/6 (0.7, max 3) | 6/6 (0.7, max 1) | 6/6 (1.0, max 5) | 6/8 (3.1, max 12) | 6/6 (0.3, max 2) | 2/6 (0.5, max 2) | 2/2 (1.5, max 3) | 8/8 (0.0, max 0) | 54/64 (0.9, max 12) |
| 2026-12-29 | 004d80bf | keyword+vector | 50 | 0 | 0.55 | 15/16 (0.8, max 6) | 4/6 (1.2, max 3) | 6/6 (0.5, max 1) | 6/6 (0.3, max 2) | 6/8 (3.1, max 12) | 6/6 (0.0, max 0) | 3/6 (1.2, max 5) | 2/2 (1.5, max 3) | 8/8 (0.0, max 0) | 56/64 (0.9, max 12) |
| 2026-12-29 | 004d80bf | keyword+vector | 50 | 0 | 0.65 | 15/16 (1.1, max 13) | 6/6 (1.0, max 2) | 6/6 (0.5, max 1) | 6/6 (0.7, max 4) | 6/8 (4.2, max 16) | 6/6 (0.0, max 0) | 5/6 (1.7, max 6) | 2/2 (4.0, max 8) | 8/8 (0.0, max 0) | 60/64 (1.3, max 16) |
| 2026-12-29 | 004d80bf | keyword+vector | 50 | 0 | 0.75 | 16/16 (2.1, max 22) | 6/6 (1.2, max 3) | 6/6 (0.5, max 1) | 6/6 (0.7, max 4) | 1/8 (14.1, max 27) | 6/6 (2.2, max 4) | 6/6 (1.8, max 7) | 2/2 (10.5, max 21) | 8/8 (0.0, max 0) | 57/64 (3.2, max 27) |
| 2026-12-29 | 004d80bf | keyword+vector | 50 | 0 | 1 | 16/16 (2.2, max 23) | 6/6 (1.2, max 3) | 6/6 (0.5, max 1) | 6/6 (0.7, max 4) | 0/8 (28.0, max 28) | 6/6 (2.3, max 4) | 6/6 (1.8, max 7) | 2/2 (14.0, max 28) | 8/8 (0.0, max 0) | 56/64 (5.1, max 28) |

Below (ADR 0097): a selection follows the rank fusion. New columns: Cases (tuning is recall-cases.json; holdout is
recall-holdout-cases.json, another fictional user), Selection ("off" is Recall before ADR 0097), and at the end every
unexpected Fact in part 4 over all cases, wherever it ranks, and the Abstention cases with an empty part 4. "spread 0.3"
is a rule on distances that was chosen on the tuning cases and lost on the holdout cases, 60 against 64, so it is not in
the code. "model" is the choice by the chat model. The holdout cases were unseen for the spread rule only;
the prompt of the choice was written before holdout-2 (recall-holdout-2-cases.json, a third user) existed. holdout-3 is a fourth user, with answers to a question of the
assistant and Facts filed under other people, written after the review changes were committed. Its two rows at ea625296 are
the unseen ones. They led to the rule that a chosen Fact about a person brings that person's other Facts, so its later
rows are not.

| Date | Commit | Cases | Search | Limit | Min score | Max distance | Selection | Single fact | Multi-fact | Temporal | Knowledge update | Abstention | Topic shift | Cross-language | Backstory | Inflection | Total | Unexpected in part 4 | Empty Abstention |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2026-12-30 | 1c1ee7a8 | tuning | keyword+vector | 50 | 0 | 0.55 | off | 15/16 (0.8, max 6) | 4/6 (1.2, max 3) | 6/6 (0.5, max 1) | 6/6 (0.3, max 2) | 6/8 (3.1, max 12) | 6/6 (0.0, max 0) | 3/6 (1.2, max 5) | 2/2 (1.5, max 3) | 8/8 (0.0, max 0) | 56/64 (0.9, max 12) | 197 | 4/8 |
| 2026-12-30 | 1c1ee7a8 | tuning | keyword+vector | 50 | 0 | 0.65 | spread 0.3 | 15/16 (0.3, max 1) | 6/6 (1.0, max 2) | 6/6 (0.5, max 1) | 6/6 (0.7, max 4) | 8/8 (1.0, max 3) | 6/6 (0.0, max 0) | 5/6 (1.5, max 5) | 2/2 (3.5, max 7) | 8/8 (0.0, max 0) | 62/64 (0.7, max 7) | 197 | 4/8 |
| 2026-12-30 | 1c1ee7a8 | holdout | keyword+vector | 50 | 0 | 0.65 | spread 0.3 | 11/14 (1.8, max 9) | 7/10 (4.4, max 20) | 6/6 (0.2, max 1) | 6/6 (0.8, max 2) | 12/18 (3.2, max 9) | 6/6 (0.7, max 2) | 8/8 (0.6, max 4) | - | 4/4 (0.0, max 0) | 60/72 (2.0, max 20) | 513 | 1/18 |
| 2026-12-30 | 1c1ee7a8 | holdout | keyword+vector | 50 | 0 | 0.55 | off | 12/14 (1.6, max 13) | 9/10 (2.4, max 10) | 6/6 (0.2, max 1) | 6/6 (1.0, max 3) | 13/18 (3.0, max 9) | 6/6 (0.3, max 1) | 8/8 (0.5, max 2) | - | 4/4 (0.0, max 0) | 64/72 (1.6, max 13) | 350 | 2/18 |
| 2026-12-30 | 1c1ee7a8 | holdout | keyword+vector | 50 | 0 | 0.65 | off | 12/14 (1.8, max 15) | 10/10 (2.6, max 9) | 6/6 (0.2, max 1) | 6/6 (1.0, max 3) | 7/18 (6.8, max 21) | 6/6 (0.7, max 2) | 8/8 (0.6, max 4) | - | 4/4 (0.0, max 0) | 59/72 (2.6, max 21) | 894 | 0/18 |
| 2026-12-30 | 657c7f32 | holdout-2 | keyword+vector | 50 | 0 | 0.55 | off | 13/14 (1.4, max 6) | 1/10 (9.3, max 22) | 6/6 (1.5, max 3) | 6/6 (1.2, max 7) | 6/18 (8.0, max 21) | 6/6 (0.8, max 3) | 4/8 (0.4, max 3) | - | 4/4 (0.2, max 1) | 46/72 (3.9, max 22) | 569 | 3/18 |
| 2026-12-30 | 657c7f32 | holdout-2 | keyword+vector | 50 | 0 | 0.55 | model | 14/14 (0.2, max 2) | 3/10 (0.5, max 2) | 6/6 (0.7, max 1) | 6/6 (0.0, max 0) | 18/18 (0.2, max 1) | 6/6 (0.0, max 0) | 6/8 (0.2, max 1) | - | 4/4 (0.2, max 1) | 63/72 (0.2, max 2) | 19 | 15/18 |
| 2026-12-30 | 657c7f32 | tuning | keyword+vector | 50 | 0 | 0.55 | model | 15/16 (0.0, max 0) | 5/6 (0.3, max 1) | 6/6 (0.5, max 1) | 6/6 (0.3, max 2) | 8/8 (0.1, max 1) | 6/6 (0.0, max 0) | 6/6 (0.3, max 1) | 2/2 (0.5, max 1) | 8/8 (0.0, max 0) | 62/64 (0.2, max 2) | 16 | 7/8 |
| 2026-12-30 | 657c7f32 | holdout | keyword+vector | 50 | 0 | 0.55 | model | 12/14 (0.3, max 3) | 9/10 (0.2, max 1) | 6/6 (0.2, max 1) | 6/6 (0.2, max 1) | 17/18 (0.8, max 4) | 6/6 (0.2, max 1) | 8/8 (0.0, max 0) | - | 4/4 (0.0, max 0) | 68/72 (0.3, max 4) | 32 | 8/18 |
| 2026-12-30 | ea625296 | holdout-3 | keyword+vector | 50 | 0 | 0.55 | off | 16/20 (3.8, max 34) | 13/18 (10.4, max 28) | - | - | 5/22 (14.6, max 44) | - | - | - | - | 34/60 (9.7, max 44) | 1012 | 2/22 |
| 2026-12-30 | ea625296 | holdout-3 | keyword+vector | 50 | 0 | 0.55 | model | 17/20 (0.5, max 3) | 11/18 (0.6, max 2) | - | - | 22/22 (0.3, max 2) | - | - | - | - | 50/60 (0.4, max 3) | 27 | 17/22 |
| 2026-12-30 | ea625296 | holdout-2 | keyword+vector | 50 | 0 | 0.55 | model | 14/14 (0.1, max 1) | 3/10 (0.6, max 2) | 6/6 (0.7, max 1) | 6/6 (0.0, max 0) | 18/18 (0.2, max 1) | 5/6 (0.0, max 0) | 6/8 (0.4, max 2) | - | 4/4 (0.0, max 0) | 62/72 (0.2, max 2) | 21 | 15/18 |
| 2026-12-30 | ea625296 | holdout | keyword+vector | 50 | 0 | 0.55 | model | 12/14 (0.2, max 3) | 9/10 (0.1, max 1) | 6/6 (0.2, max 1) | 6/6 (0.0, max 0) | 18/18 (0.7, max 2) | 6/6 (0.2, max 1) | 8/8 (0.0, max 0) | - | 4/4 (0.0, max 0) | 69/72 (0.3, max 3) | 28 | 7/18 |
| 2026-12-30 | ea625296 | tuning | keyword+vector | 50 | 0 | 0.55 | model | 15/16 (0.0, max 0) | 5/6 (0.5, max 1) | 6/6 (0.3, max 1) | 6/6 (0.3, max 2) | 8/8 (0.1, max 1) | 6/6 (0.0, max 0) | 6/6 (0.3, max 1) | 2/2 (0.5, max 1) | 8/8 (0.0, max 0) | 62/64 (0.2, max 2) | 15 | 7/8 |
| 2026-12-30 | 8da1784a | holdout-3 | keyword+vector | 50 | 0 | 0.55 | model | 18/20 (0.7, max 5) | 15/18 (0.9, max 3) | - | - | 21/22 (0.5, max 5) | - | - | - | - | 54/60 (0.7, max 5) | 119 | 17/22 |
| 2026-12-30 | 78b3f3b3 | tuning | keyword+vector | 50 | 0 | 0.55 | model | 15/16 (0.0, max 0) | 5/6 (0.5, max 1) | 6/6 (0.3, max 1) | 6/6 (0.3, max 2) | 8/8 (0.1, max 1) | 6/6 (0.0, max 0) | 6/6 (0.3, max 1) | 2/2 (0.5, max 1) | 8/8 (0.0, max 0) | 62/64 (0.2, max 2) | 15 | 7/8 |
| 2026-12-30 | 78b3f3b3 | holdout | keyword+vector | 50 | 0 | 0.55 | model | 12/14 (0.2, max 3) | 9/10 (0.1, max 1) | 6/6 (0.2, max 1) | 6/6 (0.0, max 0) | 18/18 (0.7, max 2) | 6/6 (0.2, max 1) | 8/8 (0.0, max 0) | - | 4/4 (0.0, max 0) | 69/72 (0.3, max 3) | 28 | 7/18 |
| 2026-12-30 | 78b3f3b3 | holdout-2 | keyword+vector | 50 | 0 | 0.55 | model | 14/14 (0.1, max 1) | 3/10 (0.6, max 2) | 6/6 (0.7, max 1) | 6/6 (0.0, max 0) | 18/18 (0.2, max 1) | 5/6 (0.0, max 0) | 6/8 (0.4, max 2) | - | 4/4 (0.0, max 0) | 62/72 (0.2, max 2) | 21 | 15/18 |
| 2026-12-30 | 78b3f3b3 | holdout-3 | keyword+vector | 50 | 0 | 0.55 | model | 18/20 (0.7, max 5) | 15/18 (0.9, max 3) | - | - | 21/22 (0.5, max 5) | - | - | - | - | 54/60 (0.7, max 5) | 119 | 17/22 |
