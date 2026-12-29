# Recall keeps only the Facts near the Message

Amends ADR 0015 and ADR 0017.

## Context

- Rank fusion orders the matched Facts by rank (ADR 0017). A rank does not tell whether a Fact is about the Message, so
  part 4 was filled up to its limit and its token cap with whatever a search returned.
- The maximum cosine distance of 0.55 was a guess (ADR 0017). Measured with Qwen3-Embedding-0.6B, it left out Facts that
  answer the Message, above all across Dutch and English. A larger maximum alone brings those Facts and about twice the
  unrelated ones.
- Most unrelated Facts came from the window query, the user's last turns before the batch (ADR 0015).
- An absolute bm25 floor returns nothing in a store with a few Facts. It was withdrawn for that reason.
- The chat model is local, and its context is small. A model call before the reply delays the first token.

## Decision

After rank fusion, a pure domain function selects from the merged list and keeps its order. A Fact stays in one of three
cases: it is within `context.recall.max_distance` of the batch and at most `context.recall.spread` further than the
nearest Fact; it is within the maximum distance and shares a word with the batch; it is the Fact nearest to the window
and within the maximum distance. When no Fact qualifies, part 4 is empty. The maximum distance is 0.65 and the spread is
0.3. `context.recall.select` switches the selection off. All three are Harness Settings (ADR 0036).

## Why

- A cosine distance has the same scale in a store of two Facts and in a store of thousands. A bm25 score does not.
- A close match shows that the store holds what the Message is about, so Facts much further away add nothing.
- An exact name can lie far from the Message. A keyword match therefore skips the spread, not the maximum distance.
- A Message such as "and the budget?" names nothing. The nearest Fact to the earlier turns is enough for it.
- The Facts already carry their embeddings, so the selection needs no search, no model call and no change to the store.

## Considered options

- **A larger maximum distance alone.** Rejected. It brings about twice as many unrelated Facts.
- **A lower limit.** Rejected. It cuts the Facts a question with several answers needs, and still fills part 4 when
  nothing fits.
- **The chat model judges the matched Facts.** Not chosen. It costs a model call before each reply.
- **The same check for the Facts of a matched Relation (ADR 0007).** Rejected. The user linked two names because the
  words differ, so the distance is large for exactly those Facts. A measured example: an allergy recorded under "Mom" lies
  0.74 from a question about cooking for her that uses her name.

## Consequences

- Without an embedding of the batch, or of a Fact, there is no distance, and the Facts stay as before.
- A Fact that shares a word with the batch and is further than the maximum distance is no longer recalled.
- The find step of Erase and the related pages of a mail use the same maximum distance, so both reach further. Erase
  selects nothing for the user.
- Facts about a matched Relation still come on top, without a check.
- The two numbers belong to the embedding model. Measure them again with `make eval-recall` before a change of model.
  Choose them on the tuning cases, and check the choice on the holdout cases.
