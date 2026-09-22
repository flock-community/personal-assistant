# llama.cpp is the inference engine, with MLX on Apple Silicon

Models are served by llama.cpp over HTTP, and by MLX where the host is a Mac, both reached only through the egress chokepoint of ADR 0002 — which named local Ollama as its only adapter and is superseded on that detail. llama.cpp enforces structured output properly rather than nominally: its OpenAI-compatible endpoint accepts `response_format` carrying a schema and converts it into a grammar constraint applied at the sampler. That answers the concern PER-16 raised about local servers which accept a `json_schema` request and then do not constrain output to it.

## Considered options

Ollama was the map's assumption in PER-13 and remains workable, but llama.cpp is what it wraps, so addressing it directly removes a layer without giving anything up. LM Studio is the tidiest way to put both engines behind one API and is rejected as a proprietary application in the serving path.

## Consequences

The two engines are not interchangeable. `mlx_lm.server` has no `response_format`, no JSON schema and no grammar-constrained decoding; constrained decoding on MLX exists only outside the first-party server. The memory write path depends on enforced schemas, and v0 runs on Apple Silicon, so the leg that actually executes in v0 is the unproven one while the sound engine is the one we will not routinely exercise. Choosing the way out — keeping writes on llama.cpp, adopting an MLX engine library for constrained decoding, or deferring MLX entirely — needs a measurement on the actual laptop, and is folded into PER-24. Tool-calling support is not a criterion either way: PER-27 put memory behind pre-injected retrieval, so the write path needs schemas, not tools.
