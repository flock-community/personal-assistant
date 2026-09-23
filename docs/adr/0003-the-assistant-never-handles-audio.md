# The assistant never handles audio

## Decision

The assistant receives only text. The dictation feature of the operating system changes speech to text before the text gets to the app. The app cannot tell dictated text from typed text.

There is no audio port, no speech-to-text adapter and no audio in the capture buffer.

## Why

- Audio that the app never receives is audio the app cannot leak. This is the strongest form of the privacy claim.
- We have no need for in-app speech-to-text now. We do not build ports for needs we do not have.

## Considered options

- **Keep a speech-to-text port for a possible future engine.** Rejected. It adds code for a feature that does not exist, and it adds an asset that we must protect.

## Consequences

- Raw audio is not in the list of protected assets, not in the erasure scope of ADR 0001, and not in the capture buffer. If we add an in-app engine later, we must add audio to all three.
- The product is "text in, text out". Voice is the job of the operating system.
- Transcription quality, for example mixed Dutch and English, is a product-quality topic, not a privacy topic.
