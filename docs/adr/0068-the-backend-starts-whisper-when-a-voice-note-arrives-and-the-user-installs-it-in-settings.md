# The backend starts Whisper when a voice note arrives, and the user installs it in Settings

Amends ADR 0056 and ADR 0036.
Amended by ADR 0061: the composer of the desktop app and of a browser also records speech for Whisper.
Amended by ADR 0069: Whisper is installed and set up on the Features page, as the Feature Voice notes.

## Context

- The laptop transcribes a voice note with whisper.cpp's `whisper-server` (ADR 0056). The user starts it with
  `make whisper` in a terminal. It holds its model in memory for as long as it runs: 1.6 GB for large-v3-turbo, next
  to the chat model.
- A voice note arrives a few times a day. The chat model needs that memory during the rest of the day (ADR 0052).
- `whisper-server` loads a model in a few seconds and answers on loopback once it has loaded the model.
- To use Whisper, the user installs whisper.cpp (Homebrew on macOS, a build on Linux) and fetches a model. Today
  that is the README and `make whisper`. The user wants to do it in the client's Settings, and to switch Whisper off.
- The Hugging Face address of a model redirects to a download host. The backend's HTTP clients follow no redirect
  (ADR 0031). Hugging Face publishes the size and the SHA-256 of each model file.
- The server has no authentication (ADR 0036). Every route takes a request without an `Origin` header.
- The phone sends a voice note again later on a 5xx, and keeps it apart on a 4xx (ADR 0056).

## Decision

**On demand.** The backend starts `whisper-server` itself when a voice note with audio arrives and no server answers
at `transcription.base_url`. It starts the server on that port of loopback, in a process group of its own, with the
chosen model. It stops the server when it had nothing to transcribe for `transcription.idle_minutes`, when the user
switches transcription off, and when the backend stops. The default is 0 minutes: the server stops as soon as each
transcription is done. It never stops a server it did not start, such as one from
`make whisper`. A server it started that still runs from an earlier start of the backend is stopped when the backend
starts.

**Settings.** `transcription.enabled`, `transcription.model` and `transcription.idle_minutes` are Harness Settings
that apply live. The model is one of a fixed list of Whisper models, each with its size on disk. The client shows a
Voice notes section with the switch, the models and the state of the server: off, stopped, loading, running, or run
by another program.

**Install.** The Voice notes section has an Install button. It runs one install, in the background, that the request
cannot change: when the program is not found, `brew install whisper-cpp` on macOS, or a build of a pinned tag of
whisper.cpp on Linux; then, when the chosen model is not on disk, a download of that model by `curl` from a fixed
address. The backend checks the size and the SHA-256 of the download against the list before it keeps the file. The
user also removes a downloaded model there.

**Off.** While transcription is off or not installed, `POST /voice-notes` with audio answers 503 with the code
`transcription-off`. The phone keeps the voice note and sends it again later. The client's This phone section says
that the laptop does not transcribe now.

## Why

- A server that runs only while it transcribes leaves its memory to the chat model for the rest of the day. The cost
  is the model load for each transcription: on the user's Mac, starting large-v3-turbo and transcribing a short note
  took 1.5 s together, and the phone waits for the answer anyway. The user who dictates many short notes in a row
  raises `transcription.idle_minutes` to keep the model loaded between them.
- Harness Settings are where the user already changes the backend's behaviour, and live values need no restart.
- One fixed install cannot be steered by a caller: a request can start the install the user would start, and
  nothing else. The list fixes the address, the size and the hash of each model.
- `brew`, `git` and `curl` follow the redirects of their hosts. The backend's clients stay without redirects.
- A 503 keeps the meaning it has for the phone: send again later. An app that is older than this decision does the
  right thing.

## Considered options

- **Keep the server running while transcription is on.** Rejected. The model holds its memory all day for a few voice
  notes.
- **The desktop app starts `whisper-server`.** Rejected. It helps only when the stack runs from the desktop app, and
  it holds the memory while the app runs.
- **Setup installs whisper.cpp, and Settings only fetches the model.** Rejected by the user. The install button keeps
  the setup in one place.
- **Download the model with the backend's HTTP client.** Rejected. It follows no redirect, and the download hosts of
  Hugging Face change.
- **An Extension for Transcription.** Rejected for now by the user. It waits for a way to add Extensions that we do not
  ship.
- **Fall back to the phone's recogniser while the laptop is off.** Rejected. It transcribes English only on the
  user's phone (ADR 0057).

## Consequences

- **Processes.** The backend starts two kinds of programs: Connectors (ADR 0022) and the install and the server of
  transcription. The egress test allows the transcription module to start a process.
- **Egress.** The install's programs reach the network on their own, outside the Egress Allowlist: Homebrew or
  GitHub, and Hugging Face. Only the Install button starts them. `whisper-server` makes no outbound call, and its
  loopback origin stays on the allowlist.
- **Files.** Models are kept in `transcription.models_dir`, by default `~/models/whisper`, where `make whisper` keeps
  them. The Linux build is kept in that folder too. A file the backend did not check is used only when its name and
  size match the list. The backend writes the id of the process it started there, to stop it after a crash.
- **Contract.** `GET /transcription` returns the state; `POST /transcription/install` starts the install;
  `DELETE /transcription/models/{name}` removes a model. `HarnessSettings` gains `transcription`.
- **Programs on the path.** The backend looks for `whisper-server` on its `PATH`, in the Homebrew folders and in the
  Linux build. The install needs Homebrew on macOS, and `git`, `cmake` and a C++ compiler on Linux. It names what is
  missing.
- **Memory.** While it runs, the server holds its model in memory next to the chat model, as in ADR 0056. A smaller
  model in the list holds less.
- `make whisper` stays for a server the user runs in a terminal. The backend uses it while it answers.
- We open this decision again when the backend gets a way to add Extensions that we do not ship.
