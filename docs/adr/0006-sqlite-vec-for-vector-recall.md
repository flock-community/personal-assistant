# Embeddings are stored in the SQLite fact file with sqlite-vec

## Context

- Facts live in one SQLite file.
- Recall needs vector search on the embedding of each fact.
- ADR 0001 requires that erase also deletes the embedding.
- The backend runs on the JVM (ADR 0004) and uses the xerial SQLite JDBC driver.
- The app runs on the user's machine. We ship native binaries with it.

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

## Amendment: the Rust backend compiles sqlite-vec in (ADR 0027)

The backend no longer runs on the JVM. The `sqlite-vec` crate compiles the extension into the binary, and the store
registers it with SQLite as an auto extension. No extension file is downloaded or loaded at run time. The rest of this decision
stands: one adapter, `vec_distance_cosine` over stored vectors.
