# Recall merges a vector search and a keyword search

Amended by ADR 0097: the maximum distance is measured, and the model chooses from the merged list.

## Context

- Recall scores Facts by full-text match on their Statements (ADR 0015). A Fact that shares no word with the user's Messages is not recalled.
- The user speaks Dutch and English. A Statement follows the language of its source Message, so a Dutch Message does not match an English Statement by keyword.
- ADR 0006 stores each embedding in the fact file with sqlite-vec. The column and the vector search exist, but no code writes an embedding.
- Every model call goes through one outbound port (ADR 0002). Personal Data stays on the user's machine.
- oMLX serves each model in its model directory and recognises embedding models (ADR 0005). llama-server serves one model for each process.
- The embedding model can be absent or slow while the chat model answers.

## Decision

A local embedding model, Qwen3-Embedding-0.6B at 8 bits, turns each Statement and each Recall query into a vector. Recall runs the keyword search and the vector search, and merges the two ranked lists with reciprocal rank fusion (RRF).

## Why

- A vector search finds a Fact by meaning and across Dutch and English. A keyword search finds exact names and Lexicon Terms, which a vector search can rank low. Recall needs both.
- RRF merges by rank. A bm25 score and a cosine distance have different scales. RRF needs no weight between them.
- Qwen3-Embedding-0.6B is multilingual. It needs about 0.6 GB of RAM. oMLX and llama.cpp both serve it, so both platforms use the same model.
- The model runs on the user's machine and its calls go through the port of ADR 0002, so no Personal Data leaves the machine.

## Considered options

- **Vector search replaces the keyword search.** Rejected. It loses exact matches on names and Terms.
- **Vector search only when the keyword search finds too few Facts.** Rejected. A keyword match on one common word then hides every Fact that matches by meaning.
- **bge-m3.** Rejected. It needs about twice the RAM. We have no measurement that shows it retrieves better on our data.
- **multilingual-e5-small.** Rejected. Its published multilingual retrieval scores are lower.

## Consequences

- **Embedding moment.** Extraction embeds each new Statement and each corrected Statement before it writes them. A Correct therefore replaces the embedding with one of the new text (ADR 0014).
- **Backfill.** At start, the backend embeds each current Fact that has no embedding. This covers Facts written while the embedding model did not answer, and Facts written before this decision.
- **Failure.** When the embedding model does not answer, Recall uses the keyword search only. Extraction then saves Facts without an embedding. A failure of the embedding model never stops the reply.
- **Query.** Recall embeds the same text that it gives to the keyword search (ADR 0015). The query carries the retrieval instruction that Qwen3-Embedding expects. A Statement carries no instruction.
- **Cut-off.** The vector search leaves out a Fact whose cosine distance to the query is above a configured maximum. The first value is a guess. Calibrate it against recorded Sessions.
- **Scope of the vector search.** The vector search reads current Facts only, as the keyword search does. It compares the query with every current embedding. Add a sqlite-vec index when the number of Facts makes this slow.
- **Serving.** On Linux, a second llama-server process serves the embedding model on its own port. On a Mac, oMLX serves it next to the chat model.
- **Model change.** The store does not record which model wrote an embedding. Before a change of model, clear every embedding. The backfill then embeds all current Facts with the new model.
- **Erase.** Erase already destroys the embedding with its Fact (ADR 0001, ADR 0006). This decision adds no second store.
