# The phone can transcribe a voice note itself

Amends ADR 0056.

## Context

- ADR 0056 sends each voice note to the laptop as a WAV file, and `whisper-server` there transcribes it. A voice note
  waits on the phone as audio until the laptop is reachable, which can be hours (ADR 0010).
- The user wants a setting in the Android app to transcribe on the phone instead, and to send the transcript.
- Android 13 and later give an app an on-device speech recogniser, `SpeechRecognizer.createOnDeviceSpeechRecognizer`.
  It never sends audio off the phone; where it cannot run on the device it fails instead. It reads audio from a file
  as well as from the microphone, and in a segmented session it goes on past a pause.
- The recogniser takes one language per session. It needs a speech pack for that language on the phone.
- On the user's phone (Samsung, Android 17, Google's Android System Intelligence as the recogniser) the installed pack
  is `en-US`. Dutch is neither installed nor offered for download. A recorded English note was transcribed in under a
  second; a Dutch one failed with `ERROR_LANGUAGE_NOT_SUPPORTED`.
- `POST /voice-notes` already gives a voice note its idempotency and its Session (ADR 0056). `POST /messages` would
  answer a note that is sent again after its Session closed with `session-closed`, which the phone cannot tell from a
  refusal.

## Decision

The Android app has a Transcription setting: on the laptop, the default, or on this phone, with a language, Dutch or
English. The setting changes only on an unlocked phone.

On the phone, the app transcribes a voice note right after the recording stops, while its recording service is still
in the foreground. It feeds the WAV file to the on-device recogniser in one segmented session. The transcript replaces
the audio in the queue, and the audio is deleted. A note the phone cannot transcribe stays on the phone as audio, set
aside: the user tries again or deletes it. It never goes to the laptop on its own. When the recogniser cannot run now,
the note waits and a later drain of the queue tries again.

The app sends a transcript to `POST /voice-notes` with `Content-Type: text/plain`. The backend stores it as the
Braindump Message of the voice note exactly as it stores the laptop's transcript, without calling `whisper-server`.

## Why

- The audio leaves the phone storage within seconds of the recording, instead of waiting there until the laptop is
  reachable.
- The on-device recogniser keeps the audio inside the custody boundary: it refuses rather than sending audio to a
  server. Dictation into the Progressive Web App gives no such promise (ADR 0003, threat model).
- The recogniser is part of the phone. The app needs no native code and no model download.
- One endpoint keeps one meaning of a voice note: one capture id, one Session, the same answer to a note sent twice.

## Considered options

- **Whisper inside the app.** Rejected by the user for now, as in ADR 0056. It would transcribe Dutch and mixed Dutch
  and English, at the cost of native code and a model of several hundred megabytes.
- **Send the audio to the laptop when the phone cannot transcribe it.** Rejected by the user. Audio leaves the phone
  only while the setting says the laptop transcribes.
- **Send the transcript to `POST /messages`.** Rejected: a note sent again after its Session closed would look
  refused.
- **Transcribe in the background only, from the queue's drain.** Rejected as the only path: the recogniser may refuse
  an app without a visible screen or a foreground service. The drain remains the second path.

## Consequences

- **Dutch.** On the user's phone the setting transcribes English only. The settings say so for Dutch, and a Dutch note
  recorded with the language set to Dutch is set aside. This decision is opened again if the user needs Dutch on the
  phone: Whisper inside the app is the option for it.
- **One language per note.** A note that mixes Dutch and English is transcribed in the language the setting names.
- **Quality.** The recogniser mishears names, as Whisper does ("Anouk" became "Anuka"). Read-back and Correct apply.
- **The queue.** A transcript waits as a `.text` file, behind the device lock and outside the backup, as the audio did.
  A note the phone cannot transcribe waits as `.untranscribed` audio until the user acts.
- **Contract.** `POST /voice-notes` takes a `text/plain` UTF-8 body as the transcript. An empty one stores nothing;
  one that is not UTF-8 is a 400.
- **Development builds** carry the application id suffix `.dev` and install beside the user's own app, with storage
  of their own.
