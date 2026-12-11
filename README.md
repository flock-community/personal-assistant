# Personal Assistant

A personal assistant you can spar with: one that remembers what you concluded last time, and that you can trust with the things worth sparring about.

You say something, into a phone, on a walk, at a desk. The assistant takes it in, argues with you about it, and keeps what you landed on. Weeks later, when the subject comes back, the conversation opens already grounded in where you left it.

Two properties are load-bearing:

🔒 **Sovereign.** Your data exists in readable form only under your own custody, and the model runs on your hardware. [The threat model](docs/threat-model.md) says what is claimed today and what is not yet claimed.

📱 **At-hand.** Thought to captured, in seconds, from wherever you are. Captures made while the backend sleeps are answered when it wakes ([ADR-0011](docs/adr/0011-captures-are-answered-when-the-backend-wakes.md)), so hardware that stays awake is recommended, not required.

## 🚀 Install

`install.sh` is a setup wizard for macOS on Apple Silicon and Linux. It checks the build tools, clones the repository, installs the model server, downloads a model, asks for the Notebook folder, the optional folder of your own notes, your place and time zone, and the optional calendar and Gmail Connector, then builds your own assistant, the terminal client and the desktop app. It asks before installing anything and keeps your answers when you run it again.

```bash
bash -c "$(gh api repos/flock-community/personal-assistant/contents/install.sh -H 'Accept: application/vnd.github.raw')"
```

From a checkout, run `./install.sh`. `PA_REPO` and `PA_REF` point it at another remote or branch. The sections below are what it does, step by step.

## 🏗️ Architecture

![v0 architecture: three clients (the React PWA on the phone, the terminal client and the server-rendered browser pages) reach the laptop through a TrustedOrigins origin check; inbound adapters (the session.ws JSON API, the ReplyStream WebSocket, the topcoat pages) call a Rust hexagon core of pa-application services and ports around the pure pa-domain; outbound adapters reach the SQLite fact store and the Notebook folder locally, and cross an egress boundary only through the model gateway, the Gmail Connector and the ICS calendar](docs/architecture-v0.webp)

The backend is a Rust workspace ([ADR-0027](docs/adr/0027-rust-for-the-backend.md)): a pure domain crate, an application crate that owns the ports, adapters on both sides, and a composition root that builds one `personal-assistant` binary. Every outbound call leaves through one port, and a test fails the build when anything else could open a connection.

| | |
| --- | --- |
| [`crates/`](crates/) | The Rust crates. [`crates/README.md`](crates/README.md) has the crate map, the ports, the HTTP surface, the tests and the evaluations. |
| [`contract/session.ws`](contract/session.ws) | The Wirespec contract of the HTTP API. |
| [`client/`](client/) | The PWA (React, Vite). |
| [`desktop/`](desktop/) | The desktop app (Tauri, macOS and Linux). |
| [`CONTEXT.md`](CONTEXT.md) | The glossary: the project's vocabulary, and the words it avoids. Start here. |
| [`docs/adr/`](docs/adr/) | Architecture decisions, append-only. Open questions live in Linear, team `Personal Assistant`. |

## 🛠️ The model server

The `Makefile` picks the engine from the platform: oMLX on an Apple Silicon Mac, llama.cpp's `llama-server` (CUDA, or CPU when no `nvcc` is found) on Linux.

```
make setup    # the model server
make serve    # asks which model to fetch, then serves 127.0.0.1:8000
```

Weights live in `~/models` (`MODEL_DIR`), one directory per model, and the port is `MODEL_PORT`. `make serve` remembers the chosen model in `.model`; `make forget-model` clears it, and `make help` lists every target. oMLX serves every model in the directory, and the Model control in the client switches between them ([ADR-0024](docs/adr/0024-the-user-switches-the-chat-model-among-the-models-the-model-server-serves.md)). On Linux `llama-server` runs in router mode: it serves every chat model in `MODEL_DIR`, loads one at a time (first the one in `.model`), and the first reply after a switch waits 30 to 60 s while the model loads.

On Linux, `make setup` installs the build tools, CUDA and the `hf` CLI with `pacman` and `pipx`, and builds `llama-server` from a pinned release into `vendor/`. The backend also needs the OpenSSL headers (`libssl-dev`, `openssl-devel`, or Arch's `openssl`). The default model, Gemma 4 26B-A4B, fits in 12 GB of VRAM with its expert tensors on the CPU. Each model gets its own flags: `CPU_MOE_<name>` for a MoE model, `NGL_<name>` (GPU layers) for a dense one, `--fit` for any other, and extra preset keys in `PRESET_<name>`. The dense Qwen3.8 27B drafts with the MTP head in its `mtp/` folder and puts 24 layers on the GPU, the most that loads next to the embedding server (7 to 9 tok/s); `LLAMA_MTP=0` turns MTP off (then 32 layers, about 4.6 tok/s). Tune the rest with `LLAMA_CTX`, `LLAMA_KV_TYPE`, `LLAMA_THREADS` and `CUDA_ARCH`.

## ▶️ Running

The backend needs Rust 1.99 or newer and a C compiler.

```
make dev          # the model server (or a running one, left running), the dev backend on :8090 and the client on :5173
make backend      # only the dev backend, after `make serve`
make tui          # the terminal client against the dev backend
make assistant    # your own assistant: release build on :18080, encrypted database
make demo         # demo mode: real inference over fixture mail, calendar, tasks and notes; backend :8095, client :15173
```

The dev backend keeps its database in `dev.db` and its Notebook in `dev-notebook/` (`DEV_NOTEBOOK_PATH`), both git-ignored, so test conversations never mix with yours.

### 🎬 Demo mode

`make demo` shows the assistant without your data ([ADR-0073](docs/adr/0073-a-demo-mode-runs-real-inference-over-fixture-mail-calendar-tasks-and-notes.md)). The model and web search are real. Gmail, the calendar and Todoist answer from `demo/mail.json`, `demo/calendar.json` and `demo/tasks.json`, and the Vault is a copy of `demo/vault/`. The database, the Notebook and the Vault copy are kept in `.demo/`; `make demo-reset` deletes them. Mail archived and tasks changed in the demo are kept until the backend stops. To show the Linked Tasks, turn on Todoist Tasks on the Features page and keep its projects. `demo/demo.toml` is the demo's configuration; `make demo-backend` runs only the backend.

To run the demo on another machine, such as a desktop with a fast GPU, start `make demo` there and put the client on your tailnet next to your own assistant, on another port:

```
tailscale serve --bg --https=10000 15173   # https://<machine>.<tailnet>.ts.net:10000
```

`demo/demo.toml` trusts the tailnet name on any port, so the page may send messages and open the reply stream. The demo has its own origin, so the browser keeps its storage apart from your own assistant's. `tailscale serve --https=10000 off` takes it off again. Without Tailscale, forward the port over SSH (`ssh -L 15173:127.0.0.1:15173 <desktop>`) and open `http://localhost:15173`.

### 🗣️ Your own assistant

`make assistant` runs the assistant you actually talk to, apart from the one you develop. Open `http://127.0.0.1:18080`, or point a client at it with `BACKEND_URL=http://127.0.0.1:18080 npm run dev` or `PA_BACKEND_URL=http://127.0.0.1:18080 make tui`. Its data is in `~/.local/share/personal-assistant/` (`ASSISTANT_DATA`), and `.claude/settings.json` denies Claude Code reads of that folder, the key folder and any `personal-assistant.db`.

The database is encrypted with SQLCipher ([ADR-0030](docs/adr/0030-the-users-own-database-is-encrypted-with-sqlcipher.md)). The key is created on the first start: in your login Keychain on a Mac (service `community.flock.personal-assistant`, account `database-key`; choose Always Allow when macOS asks), or in `~/.config/personal-assistant/database.key` on Linux (`ASSISTANT_KEY_FILE`). `dev.db` stays plain.

**Without the key your data cannot be read.** Save a copy in your password manager: `security find-generic-password -s community.flock.personal-assistant -a database-key -w` on a Mac, or the key file on Linux. The database file is safe to back up anywhere; keep the key apart from it. The encryption protects copies of the file, not your running account: a process that runs as you can still call the API or ask for the key.

### ⚙️ Configuration

Every setting has a default. To change one, copy `config.example.toml` to `config.toml` (not committed) or set the matching `PA_*` variable listed in it. Secrets come from the environment only: `LLAMA_API_KEY` or `OMLX_API_KEY`, `CALENDAR_ICS_URL` and the three `GMAIL_*` values. The `make` targets load `.env` from the repository root, so put them there.

- **The client from the backend.** Build the client (`cd client && npm run build`) and set `server.client_dir = "client/dist"` (or `PA_CLIENT_DIR`). The backend then serves the React client at `/` in place of its own pages, so a browser, or `tailscale serve`, needs only the backend's port and no `vite preview`. The Update and Restart buttons of the desktop app do not show there yet: they come through `vite preview`.
- **Calendar.** Set `CALENDAR_ICS_URL` to the calendar's secret iCal address. Anyone with that address reads the whole calendar. The model sees the next 7 days on every turn ([ADR-0023](docs/adr/0023-the-calendar-is-read-from-its-secret-ics-address-into-the-current-message.md)).
- **Web search.** Off by default ([ADR-0054](docs/adr/0054-web-search-is-a-searxng-connector-with-an-approval-for-every-query.md)). Run a [SearXNG](https://docs.searxng.org) instance with `json` in `search.formats`, set `connectors.web_search.enabled = true` (or `PA_WEB_SEARCH_ENABLED=true`) and, if it is not on `127.0.0.1:8888`, `PA_SEARXNG_URL`. Every query asks for an Approval and shows the query; only "once" is offered. `make searxng` (or `install.sh`) runs one on `127.0.0.1:8888` from `docker-compose.yml`. SearXNG then needs Docker or Podman running (`COMPOSE="podman compose"` for Podman); without it every search fails, and the Features page says SearXNG is not reachable. Web search, Gmail, the Calendar, the Vault, Mail assist and Rounds are switched on and set up on the client's Features page ([ADR-0069](docs/adr/0069-the-user-installs-sets-up-and-switches-on-features-on-a-features-page.md)); the credentials of Gmail and the Calendar still come from the environment.
- **Gmail.** Off by default ([ADR-0022](docs/adr/0022-gmail-is-a-bundled-mcp-connector-with-read-only-access.md)). Create an OAuth client of type "Desktop app" for the Gmail API, copy `.env.example` to `.env` with its ID and secret, run `make gmail-consent`, and add the `GMAIL_REFRESH_TOKEN` it prints. Nothing reaches Gmail until you answer the Approval in the client.
- **Todoist.** Not connected by default ([ADR-0046](docs/adr/0046-an-extension-joins-a-connector-to-the-assistant-through-a-contract-for-one-kind-of-data.md)). Start the backend, open the Features page, choose Todoist Tasks, enter the API token and press "Store" (it is kept in the assistant's database, [ADR-0051](docs/adr/0051-an-extension-keeps-its-own-key-value-storage-in-the-database-and-every-value-is-secret.md), and is not shown again), then turn it on with its switch and confirm what it reads and changes. Then choose which projects are kept (none at the start) and how often the Sync runs (5 minutes at the start). Their tasks appear as Linked Tasks. Without a token it cannot be turned on. Turning it off stops the reads and leaves the Linked Tasks; "Remove its data" then erases them here, and nothing at Todoist.
- **Your notes.** Off by default ([ADR-0037](docs/adr/0037-the-assistant-reads-the-users-vault-and-writes-only-in-its-own-folder.md)). Set `vault.path` (or `PA_VAULT_PATH`) to a folder of your own notes, such as your Obsidian vault, or choose it in the client's settings. The assistant sees the notes you changed last on every turn and can list, search and read the others; the notes stay on this machine, so reads ask nothing. It writes new notes (in `vault.writable_folder`, `Assistant/`, unless you name another folder), never over a file, changes a note it read, and moves a note to the vault's `.trash/`, never deleting one; it asks for an Approval for each and shows the diff ([ADR-0064](docs/adr/0064-the-assistant-changes-and-trashes-the-users-vault-notes-with-an-approval-for-each-change.md)). When Syncthing left conflict copies next to a note, it merges them into the note the same way and moves the copies to `.trash/`. It never reads hidden folders such as `.obsidian` or the Notebook folder.
- **Notebook.** A wiki the model writes from what you tell it, in `~/vaults/assistant` ([ADR-0025](docs/adr/0025-the-notebook-is-a-wiki-the-model-writes.md)). `NOTEBOOK_PATH` moves it, and an empty value turns it off. Pages are plain markdown, so the folder opens as an Obsidian vault. Edit a page and the assistant reads the edit back as a Message. It writes and deletes only pages that carry `owned-by: personal-assistant` in their frontmatter; remove that line and the page is yours.

### 💻 The terminal client

`make tui` speaks the same HTTP contract as the PWA ([ADR-0026](docs/adr/0026-a-terminal-client-speaks-the-same-http-contract.md)). `/help` lists the commands: `/sessions` (or Ctrl+O), `/new`, `/close`, `/notebook` and `/audit`.

### 🖥️ The desktop app

The desktop app runs the model server and your own assistant from this checkout and shows the client in its own window ([ADR-0029](docs/adr/0029-a-macos-desktop-app-runs-the-stack-from-a-checkout.md), [ADR-0053](docs/adr/0053-the-desktop-app-also-runs-on-linux.md)). Run `make serve` once first to choose a model.

```
make desktop            # macOS: builds the app into desktop/src-tauri/target/release/bundle/macos/
make desktop-install    # Linux: builds it and adds "Personal Assistant" to the application launcher
make desktop-dev        # runs it from its sources
```

Linux needs the WebView first (`webkit2gtk-4.1` on Arch, `libwebkit2gtk-4.1-dev` with apt, `webkit2gtk4.1-devel` with dnf). If the window stays empty on an NVIDIA GPU, start it with `WEBKIT_DISABLE_DMABUF_RENDERER=1`.

The app uses whatever already answers on :8000, :18080 and :14173 and starts the rest. Quitting it stops what it started, except that it asks whether the model server keeps running, so the model stays loaded; the next start takes that server over, and `make dev` can use it. `keep_model_server = true` or `false` in the app's `config.toml` answers the question for good. The model server's output is in `model-server.log` next to the app's log. The Assistant menu has Restart, Update (`git pull`, a release build, then a restart) and Open Log. The client's header offers Update, and Restart after `make desktop`, in the window and in a browser on :14173 (ADR 0035). `repo_path` in the app's `config.toml` (`~/Library/Application Support/community.flock.personal-assistant/` or `~/.config/community.flock.personal-assistant/`) points it at another checkout.

On a machine without a desktop session (a server you reach in a browser over `tailscale serve`), `make stack` runs the same stack without a window ([ADR-0060](docs/adr/0060-a-headless-runner-runs-the-stack-without-the-desktop-app.md)). It builds without WebKitGTK, logs to the terminal and to `~/.local/state/personal-assistant-stack/stack.log`, and stops the stack on Ctrl+C or SIGTERM. The client's Update and Restart buttons work as with the desktop app; after an update that rebuilt the runner itself, it restarts on its own. Anyone who reaches the client can trigger a `git pull`, a build and a restart, the same reach as the API.

### 📲 Installing on a phone

The installed app needs HTTPS. Enable HTTPS certificates for your tailnet, then serve the build on it:

```
cd client && npm run build && BACKEND_URL=http://127.0.0.1:18080 npm run preview -- --port 14173   # proxies to your own assistant
tailscale serve --bg 14173                                                        # https://<machine>.<tailnet>.ts.net
```

Open the `ts.net` URL on an iPhone and use "Add to Home Screen" in Safari. On Android, use the app below instead. Everything listens on loopback only and the backend has no authentication of its own, so `tailscale serve` is the only way in from another device.

### 🎙️ Voice notes from the side button (Android)

The Android app in [`android/`](android/) records a Braindump from the phone's side button, also while the phone is locked ([ADR-0056](docs/adr/0056-an-android-app-records-voice-notes-and-the-laptop-transcribes-them.md)). Press to start, press again to stop. The note waits on the phone until the laptop is reachable; the laptop transcribes it with Whisper and the assistant answers in a new Session. The audio is then deleted from the phone and is never stored on the laptop.

Whisper is set up on the client's Features page, under **Voice notes** ([ADR-0068](docs/adr/0068-the-backend-starts-whisper-when-a-voice-note-arrives-and-the-user-installs-it-in-settings.md), [ADR-0069](docs/adr/0069-the-user-installs-sets-up-and-switches-on-features-on-a-features-page.md)): **Install** gets whisper-server (Homebrew on macOS, a build on Linux) and downloads the chosen model, checked against its hash. The backend starts Whisper when there is speech to transcribe and stops it as soon as the transcription is done (raise *Stop Whisper after* in its settings to keep it loaded between notes), so its memory goes back to the chat model; switch it off there and voice notes wait on the phone. A smaller model holds less memory. `make whisper` still runs a server in a terminal, which the backend uses and never stops. While Whisper can transcribe, the composer in the desktop app and in a browser also has a microphone: press it, speak, press again, and the text lands in the message box for you to check and send ([ADR-0061](docs/adr/0061-the-client-records-speech-in-a-conversation-and-whisper-on-the-laptop-writes-it-into-the-composer.md)).

```
make android-install         # with the phone on USB debugging; needs the Android SDK and JDK 17+
make android-test            # the app's unit tests and lint
make android-device-test     # the bridge on a real WebView; needs a running emulator or a phone on USB
```

The app is also on Google Play in internal testing, for a time. An app that is older than the client still works: the client makes only the calls the app knows, and asks for an update.

On Android the app is also the client ([ADR-0044](docs/adr/0044-the-android-app-is-the-client-on-android.md)): its **Assistant** icon opens the full web client, everything the PWA does. The microphone next to **New session** in the Sessions panel opens the recorder and records a voice note, which the assistant answers in a new Session; **‹ Assistant** or back returns to the client. Open it once, unlocked, and enter the `https://<machine>.<tailnet>.ts.net` address. The address, the transcription and the language are in the client's Settings under **This phone**, with **Reload** for a page that is stuck; the app asks before it moves to another address, and the Voice notes view wears the client's theme ([ADR-0045](docs/adr/0045-the-app-and-the-client-talk-in-messages-and-the-client-sends-its-look.md)). After a voice note is stored, the client offers to open its Session. Text or a link shared to the app from another app lands in the composer of a new Session. Then bind the side button: make the app the digital assistant app (Settings → Apps → Default apps → Digital assistant app) and set Settings → Advanced features → Side button → Press and hold to the digital assistant. Tailscale must be on for the client to load and for a note to leave the phone. The side button starts a recording and stops it again, also from the lock screen, where only the recorder shows.

### 🧪 Tests

```
make check                    # the workspace: cargo fmt --check, clippy -D warnings, cargo test (what CI runs)
cd client && npm run check    # the client: types, unit tests, build
cd client && npm run e2e      # the client against an in-process fake backend
cd client && npm run e2e:real # the client, the Rust backend, a stub model server and a fake Gmail
```

`FAKE_BACKEND=1 npm run dev` runs the client on the same fake. The evaluations (`make eval-sparring`, `make eval-extraction` and the others in [`crates/README.md`](crates/README.md#evaluations)) measure and do not fail, except `mail-verdict`, which has a pass bar; commit the rows they append to `crates/eval/results/`.

## 📍 Status

Slices 0, 1 and 1b of [the tracer bullet](docs/spec/v0-tracer-bullet.md) are built, and parts of the later slices:

- ✅ **Memory.** Sessions and Facts in SQLite; Extraction after each reply, Recall by keyword and embedding before the next ([ADR-0015](docs/adr/0015-recall-runs-before-the-reply-and-extraction-after-it.md), [ADR-0017](docs/adr/0017-recall-merges-vector-and-keyword-search.md)); [Context Assembly](docs/spec/context-assembly.md), [Onboarding](docs/spec/onboarding.md), Consolidation into Thread summaries, and the Notebook.
- ✅ **Conversation.** Sparring and Braindump, [streamed replies](docs/spec/streaming.md), captures while the laptop sleeps, the model switcher, the terminal client and the desktop app.
- ✅ **Outbound calls.** One port with Approvals and Disclosures ([ADR-0020](docs/adr/0020-every-outbound-call-goes-through-one-port-with-approval-and-disclosure.md)), Blocked Calls recorded at `/blocked-calls` ([ADR-0031](docs/adr/0031-outbound-calls-nothing-the-user-allowed-are-blocked-and-recorded.md)), the Gmail Connector and the calendar.
- ✅ **Todoist.** The Sync keeps the tasks of the projects you choose as Linked Tasks, read only.
- ✅ **Control.** Privacy Status lists every "always" Approval and Disclosure, each one revocable or erasable. Erase of a Fact is asked in your own words and confirmed in the client ([ADR-0013](docs/adr/0013-erase-is-requested-in-a-session-and-confirmed-outside-the-model.md)). People can be renamed, unlinked or erased ([ADR-0033](docs/adr/0033-the-user-renames-unlinks-and-erases-a-relation-in-the-client.md)).

Not built yet:

- 🚧 Erase of the Message a Fact came from ([ADR-0001](docs/adr/0001-erasure-path-in-a-bitemporal-store.md)). Until then the threat model does not claim that what you erase is destroyed.
- 🚧 The erase confirmation of a person does not yet list the Facts about you that mention them.
- 🚧 Blocked Calls in Privacy Status and the Audit Export.
- 🚧 The count of pending captures in Privacy Status ([ADR-0010](docs/adr/0010-the-capture-buffer-drains-in-the-foreground.md)).

The project is built by deciding before building: open questions are worked one at a time in Linear, and decisions that are hard to reverse become ADRs.
