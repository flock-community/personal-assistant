# The backend is Kotlin on the JVM

PER-21 kept Kotlin, TypeScript and Rust open, to be settled on ecosystem constraints. Owning the memory store (PER-12) and pre-injecting retrieval (PER-27) mean we switch a framework's memory features off rather than buy them. That left agentic buildability, where koog leads: it is past 1.0 and has a stability policy, while its rivals churn. Expertise decided only because those axes came out level.

## Considered options

Rust was rejected because the agent loop uses almost none of its strengths. Each turn is I/O: read SQLite, build a prompt, then wait seconds while llama.cpp, already native code, generates tokens. Speeding up milliseconds of backend work changes nothing a user notices. TypeScript's in-process node-llama-cpp is the same llama.cpp, so its advantage is one loopback hop. PER-26 has not finished surveying TypeScript frameworks.

## Consequences

koog is integrated by inversion: our store backs its history, and its memory types stay out of the domain. This ADR is reopened if PER-26 finds a TypeScript framework that beats koog on buildability, or if a spike shows Gradle's edit-and-test loop is too slow.
