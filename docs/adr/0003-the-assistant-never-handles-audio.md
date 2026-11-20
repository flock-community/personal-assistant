# The assistant never handles audio

## Context

- The user speaks and types to the assistant.
- macOS and iOS have a dictation feature. It changes speech to text in each text field.
- Raw audio is sensitive personal data. It contains the voice of the user and everything they say.
- We have no need now for in-app speech recognition.

## Decision

The assistant receives only text. The dictation feature of the operating system changes speech to text before the text gets to the app. The app cannot tell dictated text from typed text.

There is no audio port, no speech-to-text adapter and no audio in the capture buffer.

## Why

- The app cannot leak audio that it never receives. No code path, store or backup of the app holds audio.
- We have no need for in-app speech-to-text now. We do not build ports for needs we do not have.

## Considered options

- **Keep a speech-to-text port for a possible future engine.** Rejected. It adds code for a feature that does not exist, and it adds an asset that we must protect.

## Consequences

- Raw audio is not in the list of protected assets, not in the erasure scope of ADR 0001, and not in the capture buffer. If we add an in-app engine later, we must add audio to all three.
- The app accepts text and returns text. The operating system handles voice input.
- Transcription quality, for example for mixed Dutch and English, is a product-quality topic. It has no effect on privacy, because the app never receives the audio.

## Amendment: voice notes (ADR 0034)

The Android app records voice notes, and the backend sends their audio to a Whisper server on the laptop. The
assistant therefore handles audio in two places: the queue of the Android app, and the memory of the backend for the
time of one transcription. Neither stores audio after the backend acknowledges the voice note. Audio is in the list of
protected assets and in the Capture Buffer of the Android app. It is not in the erasure scope of ADR 0001, because
the laptop never stores it.

What the user dictates into the Progressive Web App is still transcribed by the operating system, and the rest of this
decision holds for it.

## Amendment: speech in a conversation (ADR 0053)

In the desktop app and in a browser, the composer records speech and the backend transcribes it with Whisper on the
laptop, into the composer. The page holds the audio in memory until the answer; the backend holds it for one
transcription. Neither stores it.
