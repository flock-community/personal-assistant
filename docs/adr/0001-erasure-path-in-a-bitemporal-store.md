# The fact store keeps history, with a physical erasure path

## Context

- The assistant keeps facts about the user, and each fact has a validity interval. Old facts stay, so the assistant can see how the user changed.
- The product promises that the user owns their data. When the user erases something, it must be gone.
- One fact exists in more than one place: the fact row, the full-text index, the embedding, the source Message, and summaries that consolidation writes.
- An LLM writes the summaries. We cannot reliably edit one fact out of such text.

## Decision

The fact store keeps history, and the user can also erase data. We use two operations:

- **Supersede** closes the validity interval of a fact. The history stays.
- **Erase** deletes the row, its full-text index entry, its embedding and its source Message.

When we erase a fact, we also erase each consolidation summary made from that fact. Then we make the summary again from the facts that remain. We do not edit the summary, because we cannot reliably remove one fact from text that an LLM wrote.

## Why

The privacy claim is "when you erase something, it is gone". A store that keeps history alone does not keep that claim, because it never deletes history.

## Considered options

- **Invalidation only.** Rejected. It hides a fact from recall but does not delete it. The claim is deletion.
- **Crypto-shredding.** Rejected. Full-text search and vector search cannot run on encrypted data.

## Consequences

- Erase has no effect on exports or backups that the user already made.
- Erase takes effect at the next turn, not during the current turn.
- The threat model states both limits.
