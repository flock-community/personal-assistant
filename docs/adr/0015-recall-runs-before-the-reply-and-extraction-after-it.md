# Recall runs before the reply, and Extraction is a second turn after it

Amended by ADR 0094: the model chooses which recalled Facts the reply gets.

## Context

- Before this decision, the backend extracted Facts from each Message before the reply. The user waited for one extraction call for each Message.
- The extraction call chose the Thread, and recall read only the Facts of that Thread. The first reply of a Session therefore depended on extraction.
- The reply is for the user. Writing Facts is for the store. The two have different inputs and different failure costs.
- The reply sees the recalled Facts. A turn that follows the reply can judge those Facts against what the user said and against what the reply worked out.
- Only full-text search over Statements exists. Embeddings do not exist yet (ADR 0006).
- The backend runs on a laptop that sleeps (ADR 0011).

## Decision

For each batch of Messages from the user, the backend runs three steps in this order:

1. **Recall.** The backend searches all Statements, across all Threads, with the text of the batch and of the user's Messages in part 5. Part 5 holds the same turns that the reply sees (ADR 0012). The assistant's replies are not part of the search. The model does not choose the search. The result is the Facts with the highest score, and the Threads that hold them. The Thread of the last Extraction of the Session also counts as a matching Thread. Part 3 shows the matching Threads, part 4 shows the Facts (ADR 0012).
2. **Reply.** The model replies to the user with the recalled Facts in view.
3. **Extraction.** A second turn in the same conversation, after the reply. The model returns the new Facts, the Supersedes and Corrects of recalled Facts, the Thread label of each new Fact, and the session state. What the user said enters as `asserted` and points to the user's Message. What only the reply worked out enters as `inferred` and points to the reply.

## Why

- The user does not wait for the store to be written.
- Recall no longer depends on the choice of Thread, so the first reply of a Session can recall Facts from any earlier Session.
- The Extraction turn continues the reply conversation, so the engine reuses the processed prompt, and the model judges Supersede and Correct against the Facts it just used.

## Considered options

- **Extract before the reply.** Rejected. The user waits for it, and recall depends on it.
- **Extraction as a separate call with its own prompt.** Rejected. It cannot see the reply, so it cannot record what the reply worked out, and the engine processes a second prompt.
- **Search with the current batch only.** Rejected. A short reply such as "yes, and the budget?" names nothing, so it recalls nothing.
- **Search with the assistant's replies too.** Rejected. A reply repeats the Facts it was given, so they are recalled again after the user moved on.
- **The model writes its own search queries.** Rejected. Small models call memory tools unreliably (ADR 0012).
- **Recall only at the start of a Session and on a topic shift.** Rejected. Recall fires on every batch, so each reply sees the Facts that match what the user says now.

## Consequences

- **Provenance.** An `inferred` Fact may only Supersede an `inferred` Fact. A conclusion of the assistant never closes what the user said.
- **Thread summaries.** Part 3 shows the Thread summary of each matching Thread. Consolidation writes Thread summaries. Until Consolidation exists, part 3 shows the Thread name only.
- **Lexicon.** Part 3 shows the Lexicon of the Thread of the last Extraction only. The Lexicon decides how words resolve in the current conversation, and the part 3 cap is small.
- **No duplicates.** Recall leaves out the Facts that part 2 (Preferences) and part 3 (Lexicon) already show.
- **Facts the model already sees as Messages.** Recall leaves out a Fact whose source Message is in part 5 or in the current batch. The model reads that Message verbatim, so the Statement adds nothing. The rule matches Message ids, so a Fact from another Session is never left out. A Message that has left part 5 still reaches the reply through its Statements.
- **Older Messages.** Recall searches Statements only, not the Messages of the Session that have left part 5. Text that produced no Statement, such as a question, is not recalled. Open this again when recorded Sessions show the assistant losing earlier questions.
- **Balance.** The part 3 and part 4 caps and a minimum score set how much of each enters the prompt. All three are configuration.
- **Window first.** The start of part 5 depends on the caps and the size of part 7, not on what Recall returns. The backend computes the part 5 turns before Recall, and Context Assembly uses the same turns.
- **Weight.** Every word of the search counts the same, whatever Message it comes from. When recorded Sessions show older turns crowding out the current batch, weight by recency.
- **Search.** Recall scores by full-text match. Embedding similarity can replace the score later without a change to Context Assembly.
- **Prompt cache.** Parts 3 and 4 can change on every batch. The engine then processes part 5 again for that turn. Measure the cost before the window grows.
- **Order.** The steps of one Session run in order: Recall, reply and Extraction of one batch finish before the Recall of the next batch starts. A fast user reply can wait for the previous Extraction.
- **Restart.** The backend records for each batch whether Extraction ran. At start, it runs each missing Extraction. It rebuilds the reply prompt from the stored Messages and the Facts that the reply recalled. An Extraction that the model did not answer, for example because the model server was not running, stays missing and runs at the next start.
- **Output that does not parse.** The backend logs the failure, marks the Extraction as done, and writes nothing. A retry is a later decision.
- **Long input.** Extraction runs once for each chunk of a long input, in order. Each run follows the reply and carries one chunk. This replaces the extraction before the reply in `docs/spec/context-assembly.md`, which now follows this ADR.
- **Session state.** The session state that the next reply sees is the one the last Extraction wrote. It is one batch behind the current batch.
- **Close-time Facts.** A close-time Fact (ADR 0012) for a decision that an Extraction already inferred Supersedes that Fact. It does not add a second Fact.
- **Recalled Facts named to the user.** The reply names a recalled Fact once in a Session, with its date, the first time it enters part 4.

## Amendment: two queries, not one (PER-83)

The Weight consequence fired: measured on a synthetic evaluation set, not on recorded Sessions as this ADR named. A
batch joined with the full text of part 5, up to about 9,500 tokens, forms one full-text query. FTS5 sums a `bm25`
score per matched phrase, so a Fact's score grows with how much of the long query it touches: Facts named in the
current batch sank to the bottom of the ranked list, crowded out by Facts that only matched words scattered across
old turns.

Recall now searches two queries instead of one: the batch, and the last `context.recall.window-turns` user turns of
part 5 before the batch (default 4), each with its own keyword and vector search. The four ranked lists are merged by
RRF in the order batch keyword, batch vector, window keyword, window vector, so RRF's tie rule favours the batch. The
vector query embeds the batch on its own; the earlier 2,000-token averaged embedding was not the query the embedding
model was meant to see. `SqliteFactStore` still runs one search per query text; it does not learn which Messages form
a query (ADR 0012).

**Accepted cost.** A subject named only in a part 5 turn older than the window is no longer recalled by keyword.

## Amendment: window-limit removed, final k is the lever (PER-90)

The two-query amendment above added `context.recall.window-limit` to cap the window lists' candidates separately
from `context.recall.limit`. Three sweeps, at (limit 15, min-score 2) before the PER-88 query-builder fix and at
(limit 15, min-score 0.0 and 2) after it, tried {3, 5, 10} and found no value that cleared the Abstention bar without
also dropping a reached Fact below rank 3 elsewhere (`src/eval/recall-results.md`). Most of the noise `window-limit`
was meant to cut comes from the batch list, which it never touched.

`context.recall.limit` (the final k applied to the fused, deduplicated result) is the only lever that bounds part 4
on a query nothing answers, because it is the one cap every list passes through. A sweep of it alone (`recall.limit`
at 3, 5, 8, 15, 50; keyword, min-score 0.0) is the first setting to bring both history-carrying Abstention cases
(electrician quote, Mila's room colour) under the bar of 3 unexpected Facts — at k=3 only, where it also holds
Temporal to 3/6 (from 6/6 at k >= 8), Multi-fact to 2/6 (from 3/6), Single fact to 10/16 (from 11/16), and
Cross-language to 0/6 (from 2/6). No k in {5, 8, 15, 50} clears the Abstention bar for either case. `window-limit`,
`RecallSettings.windowLimit` and the evaluation's Window limit column are removed; the window lists are capped by
`context.recall.limit` like the batch lists.

## Amendment: naming withdrawn, the client dot carries the date instead (PER-102)

The Consequences section's "Recalled Facts named to the user" line is withdrawn. The reply uses a recalled Fact
without stating where it came from.

On 2026-09-25, a day after this ADR and the first framing prompt were written together, commit `7c5de0b` reverted the
naming behaviour: the framing showed the record format (date · provenance · statement) in every prompt, and the model
copied that format into replies, fabricated records against a fresh database, and presented the user's own message
back as something recalled. The framing prompt was rewritten so the reply uses records without citing them, and names
the date, in everyday words, only if the user asks how it knows.

The same PR (`b25dcec`) added the client's info dot on the reply. It shows every Fact in the reply's recalled list,
each with its date, whether or not the model names it in the text. That is what keeps recall from being silent in
ADR 0012's sense now, in place of the wording rule this ADR originally relied on.

**Accepted cost.** A user who never opens the dot is not told in-flow that a Fact is old.

## Amendment: Connector tools (ADR 0021)

The rejection of search queries that the model writes holds for Recall. ADR 0021 lets the model write the arguments of
a Connector Lookup, such as mail search words. Each such call leaves only with the user's Approval (ADR 0020).
Extraction writes no Facts from a Connector's result.
