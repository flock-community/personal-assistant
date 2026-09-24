# llama.cpp is the inference engine, with oMLX on Apple Silicon

## Context

- The app runs on the user's laptop. Memory and GPU are limited.
- We want mixture-of-experts models. They run well only when we control where the expert tensors go.
- The write path turns model output into facts. It needs output that always matches a JSON schema.
- The main development machine is a Mac with Apple Silicon.
- Note (2026-09-24): a Linux desktop with an NVIDIA GPU is a second deployment target. It runs llama.cpp with CUDA (PER-37).

## Decision

llama.cpp serves the models. On Apple Silicon, oMLX serves them. Both engines are adapters behind the port of ADR 0002. They replace the Ollama adapter.

## Why

- llama.cpp gives access to the settings that matter for mixture-of-experts models: expert placement on CPU and GPU, KV-cache quantisation, batch size and thread count. We can tune the model for the hardware.
- llama.cpp enforces the JSON schema during sampling. The write path needs this, because each output that does not match the schema stores an incorrect fact.

## Considered options

- **Ollama.** Rejected. It hides these settings. Newer models run on its own engine, so schema enforcement is different for each model.
- **LM Studio.** Rejected. It is proprietary software in the serving path.

## Consequences

- oMLX enforces schemas only when you install it with the `grammar` extra. Without the extra, it uses a prompt instruction and sends a `Warning` header.
- We install the `grammar` extra. The adapter treats the `Warning` header as an error.
