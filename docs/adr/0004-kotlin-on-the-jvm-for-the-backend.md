# The backend is Kotlin on the JVM

Superseded by ADR 0027: the backend is written in Rust.

## Context

- We looked at the languages that other personal assistants use. The shortlist was TypeScript, Python, Kotlin and Rust.
- The team has most experience with Kotlin.
- The model runs in a separate local process (see ADR 0005). The backend talks to it over HTTP.
- We own Recall and the retrieval step. Local models do not call tools reliably.
- The write path needs output that matches a JSON schema.

## Decision

We write the backend in Kotlin on the JVM. We talk to the model through a small OpenAI-compatible HTTP client of our own. We do not use an agent framework in v0.

## Why

- We own Recall and we add retrieval results to the prompt ourselves. So we do not use the memory features of a framework.
- Local models do not call tools reliably. So tool calling from a framework gives us little.
- What remains is: send a message list, stream the reply, and send a JSON schema for the write path. Each language can do this with a small HTTP client.
- So the framework no longer decides the language. Kotlin and TypeScript were equal for this work. The team knows Kotlin better.

## Considered options

- **Rust.** Rejected. Each turn waits for I/O: read SQLite, build a prompt, then wait seconds for the model. Faster backend code does not change what the user sees.
- **Python.** Rejected. It has the largest LLM ecosystem, but we use little of it: no framework memory, retrieval or tools. The team has less experience with Python. A Python runtime is also harder to ship inside a local app.
- **TypeScript.** Equal on the technical points. Its in-process llama.cpp binding saves only one local network call. No TypeScript agent framework was better than koog:
  - **LlamaIndex.TS**: deprecated and archived.
  - **VoltAgent**: a layer over AI SDK, one major version behind it.
  - **OpenAI Agents SDK**: changes the most, and sends traces to OpenAI by default.
  - **Mastra**: open-core, with restricted code inside `@mastra/core`.

## Consequences

- The LLM client is an adapter behind the inference port. It is not part of the stack decision.
- The client sends `response_format` with `json_schema` to both engines of ADR 0005.
- koog is an option for later, for example for its strategy graph, tool calling or tracing. If we use koog:
  - Our store keeps its history. koog types stay out of the domain.
  - First, make sure that koog sends the schema and does not replace it with a prompt instruction.
  - koog has no llama.cpp or MLX client. It must use its OpenAI client with a custom base URL.
- We open this decision again if the Gradle edit-and-test loop is too slow.
