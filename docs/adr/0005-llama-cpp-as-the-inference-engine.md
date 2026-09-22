# llama.cpp is the inference engine, with oMLX on Apple Silicon

Models are served by llama.cpp, and by oMLX on a Mac. Both sit behind the chokepoint of ADR 0002, replacing its Ollama adapter. llama.cpp is the best-in-class local engine. It also exposes the settings that matter for mixture-of-experts models: where expert tensors are placed across CPU and GPU, KV-cache quantisation, and batch and thread sizes. That lets us fit a model to the specific hardware instead of accepting a wrapper's defaults. It also enforces schemas in the sampler, which the write path needs because one malformed output becomes a corrupt fact.

## Considered options

Ollama hides exactly those settings. It has also moved newer models onto its own engine, so schema enforcement varies by model. LM Studio was rejected because it would put a proprietary application in the serving path.

## Consequences

oMLX enforces schemas only when installed with its `grammar` extra. Otherwise it silently falls back to a prompt instruction, which a `Warning` header reveals. We install the extra and the adapter treats that header as an error. PER-24 compares the two engines on this laptop, measuring tokens per second and schema conformance.
