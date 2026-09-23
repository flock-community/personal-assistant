# The fact store is bitemporal, with a physical erasure path

## Decision

The fact store keeps history, and the user can also erase data. We use two operations:

- **Supersede** closes the validity interval of a fact. The history stays.
- **Erase** deletes the row, its full-text index entry, its embedding and its source utterance.

When we erase a fact, we also erase each consolidation summary made from that fact. Then we make the summary again from the facts that remain. We do not edit the summary, because we cannot reliably remove one fact from text that an LLM wrote.

## Why

The privacy claim is "when you erase something, it is gone". A bitemporal store alone does not keep that claim, because it never deletes history.

## Considered options

- **Invalidation only.** Rejected. It hides a fact from recall but does not delete it. The claim is deletion.
- **Crypto-shredding.** Rejected. Full-text search and vector search cannot run on encrypted data.

## Consequences

- Erase has no effect on exports or backups that the user already made.
- Erase takes effect at the next turn, not during the current turn.
- The threat model states both limits.
