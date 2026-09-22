# The backend is Kotlin on the JVM

PER-21 kept Kotlin, TypeScript and Rust open, to be settled on ecosystem constraints. Owning the memory store (PER-12) and pre-injecting retrieval (PER-27) mean we switch a framework's memory features off rather than buy them. That left agentic buildability, where koog leads: it is past 1.0 and has a stability policy. The TypeScript options break more often: AI SDK ships a major every five to six months, the OpenAI Agents SDK allows breaking changes in every 0.x minor and has shipped seven since June, and Mastra publishes hundreds of versions a quarter. Expertise decided only because those axes came out level.

## Considered options

Rust was rejected because the agent loop uses almost none of its strengths. Each turn is I/O: read SQLite, build a prompt, then wait seconds while llama.cpp, already native code, generates tokens. Speeding up milliseconds of backend work changes nothing a user notices. TypeScript's in-process node-llama-cpp is the same llama.cpp, so its advantage is one loopback hop.

PER-26 completed the TypeScript survey and found nothing that beats koog. LlamaIndex.TS is deprecated and archived. VoltAgent is a layer over AI SDK that lags it by a major. The OpenAI Agents SDK churns hardest and exports traces to OpenAI by default. Mastra is open-core, with production-restricted code shipped inside `@mastra/core`.

## Consequences

koog is integrated by inversion: our store backs its history, and its memory types stay out of the domain. koog has no llama.cpp or MLX client, so it reaches both engines of ADR 0005 through its OpenAI client with a custom base URL. Its native Ollama path no longer counts in its favour; every candidate language would take the same route. llama-server enforces `json_schema` in the sampler, but PER-24 must confirm that koog's client actually sends the schema rather than falling back to a prompt instruction. This ADR is reopened if it does not and cannot be made to, or if a spike shows Gradle's edit-and-test loop is too slow.
