# The client records speech in a conversation, and Whisper on the laptop writes it into the composer

Amends ADR 0003 and ADR 0052.

## Context

- On the phone the user speaks a voice note, and Whisper on the laptop transcribes it into a new Session (ADR 0034,
  ADR 0052). At the desk, the user dictates into the composer with the operating system's dictation (ADR 0003).
- macOS dictation is outside the custody boundary for some languages, stops at a pause, and does not handle Dutch and
  English mixed in one sentence. Whisper does (ADR 0034).
- The user wants a microphone in the composer of the desktop app and of a browser, while Whisper is on.
- A page reads the microphone with `getUserMedia` in a secure context: an `https` origin or `http://127.0.0.1`. The
  desktop app shows the client from `http://127.0.0.1` (ADR 0029). macOS asks the user once per app, and needs
  `NSMicrophoneUsageDescription` in the app's `Info.plist`.
- `whisper-server` reads WAV without ffmpeg (ADR 0034). A browser's `MediaRecorder` writes WebM or MP4. The Web Audio
  API gives the samples, which the client can write as WAV.
- Inside the Android app the phone's own recorder records (ADR 0044).

## Decision

The composer has a microphone button in the desktop app and in a browser, while the laptop can transcribe: Whisper is
switched on, and the program and the chosen model are there, or another program runs a server. It is not shown
inside the Android app.

The user presses it to record and presses it again to stop. The client writes the speech as a WAV file, 16 kHz mono
16-bit, in memory, and sends it to `POST /transcriptions`. The backend transcribes it as it transcribes a voice note,
starting Whisper on demand, and answers with the text. It stores neither the audio nor the text. The client puts the
text into the composer at the cursor. The user reads it and sends it, or not.

## Why

- The text goes into the composer, so the user corrects a misheard name before anything is stored. Read-back and
  Correct still apply after it is sent.
- One transcription path for the phone and the desk: the same Whisper server, the same model, the same idle stop.
- No audio is stored on either side, so the erasure scope of ADR 0001 gains nothing.
- The microphone shows only when the laptop can transcribe, so a press never ends in a refusal for a reason the user
  could have seen. Operating system dictation still works in the composer.

## Considered options

- **Send the transcript as the next message at once.** Rejected by the user. A misheard word would be stored as said.
- **A voice note into a new Session, as on the phone.** Rejected. The user speaks in the conversation that is open.
- **`MediaRecorder` and ffmpeg in `whisper-server`.** Rejected. It adds ffmpeg to the install (ADR 0034).
- **The composer microphone inside the Android app.** Rejected by the user for now. The WebView needs the app to grant
  the microphone, and the phone already has its recorder.

## Consequences

- **ADR 0003.** The client now handles audio: in the memory of the page while it records, and in the memory of the
  backend for one transcription. The page holds no audio after the answer, and the Capture Buffer holds none. Raw audio
  is already a protected asset (ADR 0034).
- **Contract.** `POST /transcriptions` takes a WAV body of at most 64 MiB and answers `{ text }`. 503
  `transcription-off` or `transcription-unavailable`, 422 `transcription-unreadable`.
- **The desktop app.** Its `Info.plist` carries `NSMicrophoneUsageDescription`. macOS asks once, on the first press.
- **Offline.** A recording made while the backend is unreachable is not kept: the client says so, and the user records
  again. Text the user typed stays in the composer.
- We open this decision again if the user wants the composer microphone inside the Android app.
