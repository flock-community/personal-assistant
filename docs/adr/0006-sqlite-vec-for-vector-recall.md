# Vector recall lives in SQLite through sqlite-vec

Embeddings live in the same SQLite file as their facts, through sqlite-vec. This reverses PER-12, which chose Lucene because it recorded JDBC extension loading as unresolved. The blocker does not hold: xerial's SQLite is built with extension loading enabled.

The deciding reason is erasure. ADR 0001 requires that erasing a fact also destroys its embedding. A separate Lucene index would be a second store with its own deletion semantics. A missed delete there repeats the Graphiti failure PER-12 rejected: the fact is gone, but something derived from it is still returned. One file gives one delete path.

## Considered options

Lucene and separate vector databases were rejected because each splits erasure across two stores.

## Consequences

sqlite-vec has no JVM binding. We ship binaries for each platform, clear the macOS quarantine attribute and load the extension on every connection, all inside one adapter.
