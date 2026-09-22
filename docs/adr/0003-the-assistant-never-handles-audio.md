# The assistant never handles audio

Speech reaches the assistant as text, transcribed by the operating system's dictation layer before it ever arrives. The app receives an Utterance in a text field and cannot distinguish dictated input from typed input, so there is no audio port, no speech-to-text adapter and no audio in the capture buffer — anywhere, at any layer.

## Considered options

Keeping a nominal STT seam for a future in-app engine was rejected twice over. It is a speculative abstraction for a capability with no implementation and no decided need, which is exactly what this project's tracer-bullet discipline exists to prevent; and an audio port is a liability that would then have to be defended, where not having one is the strongest available form of the privacy claim.

## Consequences

Raw audio is absent from the protected-asset list, from the erasure closure in ADR-0001, and from the client capture buffer. Re-introducing an in-app engine later means re-acquiring all three. It also amends the PER-9 premise "voice in, text out" to "text in, text out — voice is the operating system's business", and moves transcription quality, including Dutch/English code-switching, out of the privacy discussion and into product quality.
