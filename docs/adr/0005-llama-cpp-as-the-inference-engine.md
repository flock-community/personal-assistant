# llama.cpp is the inference engine, with oMLX on Apple Silicon

## Decision

llama.cpp serves the models. On Apple Silicon, oMLX serves them. Both engines are adapters behind the port of ADR 0002. They replace the Ollama adapter.

## Why

- llama.cpp gives access to the settings that matter for mixture-of-experts models: expert placement on CPU and GPU, KV-cache quantisation, batch size and thread count. We can tune the model for the hardware.
- llama.cpp enforces the JSON schema during sampling. The write path needs this, because one bad output makes one bad fact.

## Considered options

- **Ollama.** Rejected. It hides these settings. Newer models run on its own engine, so schema enforcement is different for each model.
- **LM Studio.** Rejected. It is proprietary software in the serving path.

## Consequences

- oMLX enforces schemas only when you install it with the `grammar` extra. Without the extra, it uses a prompt instruction and sends a `Warning` header.
- We install the `grammar` extra. The adapter treats the `Warning` header as an error.
