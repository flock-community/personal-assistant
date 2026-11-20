# An Android app records voice notes and the laptop transcribes them

Replaces ADR 0003 for voice notes. Amends ADR 0009 and ADR 0010. Amended by ADR 0035: the phone can transcribe a voice note itself. Amended by ADR 0044: the app is the client on
Android, and its icon opens the client. Amended by ADR 0045: the app is also on Google Play, in internal testing. Amended by ADR 0052: the backend starts
Whisper when a voice note arrives, stops it when idle, and the user installs it in Settings.

## Context

- The user wants to press the side button of an Android phone and speak a Braindump. The phone is asleep and locked at
  that moment, and the app is not open.
- A Progressive Web App cannot be started by a hardware button, cannot show over the lock screen and cannot record
  with the screen off. ADR 0009 states that we open that decision again when a capture entry point becomes necessary
  for daily use.
- On a Samsung phone the user sets the side button to open an app: Settings, Advanced features, Side button. The
  button then starts that app's launcher activity, from sleep.
- An Android activity with `showWhenLocked` and `turnScreenOn` shows over the lock screen without an unlock. A
  foreground service of type `microphone` that a visible activity starts records while the screen is off.
- The assistant receives only text (ADR 0003). The operating system transcribes speech. On Android with Dutch that
  transcription is not on the device (threat model, the custody boundary), and no dictation field exists on a lock
  screen.
- whisper.cpp runs Whisper on the laptop. Its `whisper-server` listens on loopback, takes a WAV file and returns text.
  It transcribes Dutch and English.
- The laptop sleeps (ADR 0010). A voice note can wait hours on the phone.
- A native Android app can run work in the background and can keep its files out of the device backup. A web page can
  do neither (ADR 0010, threat model).

## Decision

A native Android app records a voice note. The side button of the phone starts a recording, and pressed again stops
the recording and queues it. The app shows over the lock screen. The side button is set to a press and hold that calls
the digital assistant app, with this app chosen as the digital assistant app. Opening the app from its icon shows the
screen and starts nothing; the user taps Record there.

The app writes each voice note to a WAV file in its private storage: 16 kHz, mono, 16-bit PCM. That directory is the
Capture Buffer for voice notes. The app sends each file to the backend at `POST /voice-notes`, with a capture id and
the capture time, and deletes the file when the backend acknowledges it.

The backend sends the audio to `whisper-server` on the laptop. It stores the transcript as a Braindump Message in a
Session that it mints for the voice note, and the reply follows as for any capture (ADR 0011). The backend does not
store the audio. It acknowledges after the Message is stored.

The Progressive Web App stays the client for everything else, on every platform.

## Why

- Only a native app can be started by the side button from sleep and record without an unlock.
- Whisper on the laptop keeps the audio and the transcription inside the custody boundary. Operating system dictation
  on Android with Dutch does not.
- Whisper handles speech that mixes Dutch and English, and a recording of several minutes. Dictation stops at a pause.
- The transcript enters as a Message, so Extraction, Recall, Correct and Erase need no change. The assistant after
  the route still receives only text.
- Audio that is not stored on the laptop needs no store, no migration and no erasure path there.
- A WAV file needs no decoder on the laptop, and a recording that was cut off is still a readable file once its header
  is repaired.

## Considered options

- **The Android on-device speech recogniser.** Rejected by the user. ADR 0003 would stand, but the recogniser needs an
  offline language pack, its quality on mixed Dutch and English is not known, and it stops at a pause.
- **Whisper inside the Android app.** Rejected by the user. The audio would not leave the phone, but the app needs
  native code and a model download of several hundred megabytes, and a phone transcribes more slowly than the laptop.
- **Keep the audio on the laptop as the voice note.** Rejected. It adds audio to the store, to the Audit Export and
  to the erasure scope of ADR 0001, for a recording that nobody asked to hear again.
- **A compressed format such as AAC or Opus.** Rejected. `whisper-server` then needs ffmpeg. A minute of WAV is 1.9 MB,
  which the tailnet carries.
- **Acknowledge on receipt and transcribe later.** Rejected. The backend would hold the only copy of the audio, and
  would have to store it. The phone already has a durable queue.
- **Add the voice note to the Session that is open.** Rejected. The server never chooses an existing Session for a
  capture (ADR 0011).

## Consequences

- **ADR 0003.** The assistant handles audio in two places: the phone's queue, and the memory of the backend for the
  time of one transcription. Raw audio is Personal Data in both. The operating system still transcribes what the user
  dictates into the Progressive Web App.
- **Protected assets.** The threat model lists audio. The queue holds plain WAV files behind the device lock, as the
  Capture Buffer of ADR 0010 holds plain text. The app excludes its storage from the device backup and from device
  transfer, which ADR 0010 could not do.
- **Erasure.** Audio is deleted from the phone on acknowledgement and is never stored on the laptop, so the erasure
  path of ADR 0001 gains no audio. Erase reaches the transcript as it reaches any Message. A voice note that still
  waits on the phone is outside Erase; the user discards a recording in the app.
- **Contract.** `POST /voice-notes` takes the WAV body and the headers `Voice-Note-Id` and `Voice-Note-Authored-At`.
  The capture id is the id of the Message and the idempotency key (ADR 0010). A voice note that is sent again joins
  the Session of its first arrival. 200 with a `sessionId` means stored; 200 without one means that nothing was said
  and nothing was stored. 503 means send again later. 422 means that the audio cannot be read: the app keeps the file
  apart until the user sends it again or deletes it.
- **Egress.** The origin of `whisper-server` joins the Egress Allowlist (ADR 0031). It is a loopback address by
  default. `make whisper` starts the server; fetching the model is the only step that reaches the network.
- **Background delivery.** The app sends at once and, while a voice note waits, every 15 minutes through WorkManager.
  This is the second drain path that ADR 0010 recorded as an option for Android. The Progressive Web App keeps its
  foreground drain.
- **The lock screen.** Anyone who holds the phone can record a voice note without an unlock. The screen over the lock
  shows the state of the recorder and the number of voice notes that wait, and nothing that was said. The address of
  the assistant can be read and changed only on an unlocked phone.
- **The digital assistant app.** The app handles the assist action, so the user can choose it in place of the
  phone's assistant. The phone then has no other assistant on that gesture.
- **The assist action records; the icon does not.** The side button's double press opens an app only as its icon
  does, so the app cannot tell the two apart. Only the assist action, the press and hold, starts or stops a
  recording. The user discards an unwanted recording on the screen.
- **A recording that is cut off** by a crash or an empty battery is kept: the next start of the app repairs its
  header and queues it. A recording stops at 25 minutes, under the 64 MiB that the route takes.
- **Transcription errors.** Whisper mishears names, as dictation does. Read-back and Correct apply. Whisper also
  writes text for some audio without speech; the backend removes its annotations such as `[BLANK_AUDIO]`.
- **Distribution.** The app is built from the checkout and installed over USB. No store sees it. Its build needs the
  Android SDK and a JDK.
- **Memory.** `whisper-server` holds its model in memory next to the chat model: 1.6 GB on disk for large-v3-turbo.
- We open this decision again if the user wants to hear a voice note again, or if the app must run on a phone that
  cannot reach the laptop for days.
