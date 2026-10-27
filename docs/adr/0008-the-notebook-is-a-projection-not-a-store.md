# The Notebook is a projection, not a store

Superseded by ADR 0025: the Notebook is a wiki that the model writes from Facts.

The two memories are one store. **Recall** is what the assistant can bring into a turn; the **Notebook** is what the user opens and reads, and it is a projection computed over the same Facts rather than an artefact written alongside them. It holds nothing Recall cannot represent, and it is computed on read rather than materialised.

The deciding reason is the same one that decided ADR-0001 and ADR-0006: one delete path. A separately authored Notebook is a second place an erased Fact can survive, which is precisely the Graphiti failure PER-12 rejected — the fact is gone, but something derived from it is still shown. It also dissolves the contradiction question rather than answering it: the record cannot disagree with recall, because there is only one thing to disagree with.

Two rules follow from applying PER-10's inference rule consistently, and both hold with no carve-outs. A Notebook page renders **Facts only, through templates** — never model-written prose, because a Consolidation summary can carry inferences that were in no Fact, and that is an inference leaving the conversation through the side door. And only `asserted` and `confirmed` Facts render; `inferred` ones appear solely in the Audit Export, which exists to show what the assistant worked out quietly. Together these take every model call out of the read path, which is what makes computing on read affordable.

## Considered options

**A parallel authored store** — markdown files or its own tables, editable independently. Rejected on the delete path above, and because it needs conflict resolution that a projection never needs.

**Adopting a PKM method.** PARA and Zettelkasten were named as inspiration and were found to be re-namings of what the model already has: PARA's Projects and Areas are **Threads**, and Zettelkasten's atomic, permanently-identified, linked notes are **Facts**. Importing either would double the vocabulary, and PARA would additionally add an Archive that collides with **Suppress** and **Erase**, which are already defined and are not the same thing.

**Materialising the Notebook** and invalidating on write. Rejected for v0: a derived copy is a second thing erasure must reach. If caching is ever needed it caches Consolidation summaries keyed to their Facts, so erasing a Fact drops the key.

## Consequences

A Notebook page is a query plus a template, so pages are deterministic and read the same every time. The cost is paid at write time instead: each Fact carries a **Statement**, written once when the Fact is extracted, and this is the only place a model is permitted to rephrase the user. The **Audit Export** therefore pairs every Statement with its verbatim Message — without that pairing a model would be paraphrasing the user for months with nothing to check it against.

A maintenance command renders the same Notebook to a folder of markdown files, which is what buys the zero-lock-in claim for nearly nothing since the renderer exists either way. That folder is **regenerated wholesale and never merged**: the user must not learn that editing a file does something, because post-v0 mutation arrives as conversation about Facts. It is also outside the erasure boundary, exactly like the exports ADR-0001 already carves out. This shape is **foundation, revisitable** — the projection decision is hard to reverse, the markdown sink is not.
