# The backend is Kotlin on the JVM

PER-21 held the bake-off between Kotlin, TypeScript and Rust genuinely open, to be settled on ecosystem constraints rather than existing expertise. The constraints came out level. PER-12's decision to own the memory substrate removed the one axis that could have forced a service boundary, and PER-27's move to pre-injected retrieval means we construct every message ourselves, so a framework's memory and history machinery is not something we are buying. What is left is agentic buildability, where koog has the best profile of any candidate — past 1.0, a written per-module stability policy, and documentation a coding agent can fetch — against AI SDK's two breaking majors in seven weeks and rig's 42 minor versions without a 1.0. Expertise is the tie-breaker applied after the axes came out level, not the argument.

## Considered options

Rust is rejected because "something new" is not a project goal, and the map's top risk is memory recall working, which no language helps with. TypeScript's strongest claim was in-process inference through node-llama-cpp, but that is the same llama.cpp reached through a Node binding, so once llama.cpp is the engine the advantage is one loopback hop. Its sweep is also incomplete — PER-26 is still open — so we are deciding on an asymmetric survey and record that we did.

## Consequences

Vector recall uses sqlite-vec, overturning PER-12's move to Lucene on the grounds that JDBC extension loading was unresolved: xerial's SQLite is built with extension loading enabled, so loading a prebuilt `vec0` binary works, at the cost of per-platform binaries and per-connection setup. That keeps facts and embeddings in one file with one delete path, which the erasure claim in ADR 0001 needs and a separate Lucene index would have split across two deletion semantics. koog is integrated by inversion: its history interfaces are backed by our own store, its `Concept` and `Fact` types stay out of the domain, and its beta memory features are unused. Spring AI and LangChain4j are not the integration path. The web framework is left open. PER-19 has not chosen a client, so the KMP shared-code argument is not counted here.
