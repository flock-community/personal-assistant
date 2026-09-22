# The fact store is bitemporal, with a physical erasure path

PER-12 settled on a bitemporal fact store whose point is that history is never destroyed, but the privacy claim requires that a user can erase something and be right that it is gone. We keep both by making them two different verbs: **supersede** closes a fact's validity interval and retains the history, and **erase** physically destroys the row, its full-text index entry, its embedding and its source utterance. Any consolidation summary derived from an erased fact is erased and re-derived rather than patched, because an LLM-written summary cannot be surgically edited — the leak that disqualified Graphiti.

## Considered options

Invalidation-only was rejected because "the assistant will not recall it" is not the claim being made. Crypto-shredding was rejected on mechanics: full-text and vector search cannot run over ciphertext, which would gut PER-12's staged retrieval plan.

## Consequences

Erasure is out of reach for exports and backups the user has already taken, and takes effect at the next turn's context assembly rather than mid-conversation. Both limits are stated in the threat model rather than papered over.
