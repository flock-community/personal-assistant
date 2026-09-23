# Vector recall lives in SQLite through sqlite-vec

## Decision

We keep embeddings in the same SQLite file as their facts, with the sqlite-vec extension. This replaces the earlier choice of Lucene.

## Why

- ADR 0001 requires that erase also deletes the embedding. With one file, there is one delete path.
- A separate index is a second store with its own delete rules. If one delete fails there, the fact is gone but data from it stays. That is the failure that made us reject Graphiti.
- The earlier reason for Lucene was that the JDBC driver maybe could not load extensions. It can: the xerial SQLite driver has extension loading enabled.

## Considered options

- **Lucene, or a separate vector database.** Rejected. Each one puts erasure in two stores.

## Consequences

sqlite-vec has no JVM binding. One adapter does this work:

- Ship the binary for each platform.
- Remove the macOS quarantine attribute.
- Load the extension on each connection.
