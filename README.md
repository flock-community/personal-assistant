# Personal Assistant

A personal assistant you can spar with: one that remembers what you concluded last time, and that you can trust with the things worth sparring about.

**Slices 0, 1 and 1b of [the tracer bullet](docs/spec/v0-tracer-bullet.md) are built**: the client, the backend and a local model are connected end to end, Sessions are stored, and Facts extracted from one Session are recalled in the next. Alongside the code the repository holds the thinking: a glossary, a threat model, and the decisions made so far. It is still in the wayfinding phase, where open questions are answered one at a time before the code that rests on them is written.

## 🚀 Install

`install.sh` is a setup wizard for macOS on Apple Silicon and Linux. It checks the build tools (Homebrew, Rust, Node, a C compiler), clones the repository, installs the model server (oMLX or llama.cpp), picks and downloads a model, and asks where the Notebook vault, your place and time zone, and the optional calendar and Gmail Connector go. It builds your own assistant and the terminal client, and on the Mac the desktop app. It asks before installing anything, writes `config.toml` and `.env`, and keeps what you entered when you run it again.

Once the repository is public:

```bash
bash -c "$(curl -fsSL https://raw.githubusercontent.com/flock-community/personal-assistant/main/install.sh)"
```

While it is private, fetch it through an authenticated `gh`:

```bash
bash -c "$(gh api repos/flock-community/personal-assistant/contents/install.sh -H 'Accept: application/vnd.github.raw')"
```

From a checkout, `./install.sh`. `PA_REPO` and `PA_REF` point it at another remote or branch. The sections "Getting the machine ready" and "Running the assistant" below are what it does, step by step.

## 🧠 What it is

You say something, into a phone, on a walk, at a desk. The assistant takes it in, argues with you about it, and keeps what you landed on. Weeks later, when the subject comes back, the conversation opens already grounded in where you left it.

Two properties are load-bearing, and everything else bends around them:

🔒 **Sovereign.** Your data exists in readable form only under your own custody. The model runs on your hardware. This is a claim the system is held to, not a privacy posture. See [the threat model](docs/threat-model.md) for what is claimed today and, just as importantly, what is *not yet claimed*.

📱 **At-hand.** Thought to captured, in seconds, from wherever you are. An assistant you have to sit down and open is one you will not use for the things worth capturing.

The first version runs its backend on a laptop, which sleeps. Captures survive that and are answered when it wakes ([ADR-0011](docs/adr/0011-captures-are-answered-when-the-backend-wakes.md)), but anyone who wants the assistant to be at-hand as described should run the backend on hardware that stays awake. That is a recommendation, not a requirement.

Sovereignty is what licenses the depth of input that makes the assistant worth having. You will only tell it the things that let it know you *because* it is yours.

## 🏗️ Architecture (v0)

![v0 architecture: three clients (the React PWA on the phone, the terminal client and the server-rendered browser pages) reach the laptop through a TrustedOrigins origin check; inbound adapters (the session.ws JSON API, the ReplyStream WebSocket, the topcoat pages) call a Rust hexagon core of pa-application services and ports around the pure pa-domain; outbound adapters reach the SQLite fact store and the Notebook folder locally, and cross an egress boundary only through the model gateway, the Gmail Connector and the ICS calendar](docs/architecture-v0.webp)

The backend is the Rust workspace at the repository root ([ADR-0027](docs/adr/0027-rust-for-the-backend.md)): a pure domain crate, an application crate that owns the ports, adapter crates on both sides (the JSON API and reply stream the clients speak, SQLite, the model server, the calendar, the Gmail Connector, the Notebook folder) and a composition root that builds one `personal-assistant` binary. Every outbound call leaves through one port, and a test fails the build when anything else could open a connection. [`docs/architecture.svg`](docs/architecture.svg) is the editable source of the diagram.

The repository is laid out as one Cargo workspace beside the PWA client:

| | |
| --- | --- |
| [`crates/`](crates/) | The Rust crates: `domain`, `application`, `adapters`, `web`, `app` (the backend binary), `connector-gmail`, `eval` and `tui`. [`crates/README.md`](crates/README.md) has the crate map, the ports, the HTTP surface, the tests, the evaluations and what was not ported from Kotlin. |
| [`contract/session.ws`](contract/session.ws) | The Wirespec contract of the HTTP API. The PWA client generates its types from it; the backend and the terminal client write them out by hand. |
| [`client/`](client/) | The PWA (React, Vite). |
| [`desktop/`](desktop/) | The desktop app (Tauri, macOS and Linux) that runs the stack and shows the PWA. |
| `Cargo.toml`, `config.example.toml` | The workspace manifest and the backend's settings, with their defaults. |

## 📚 Where the thinking lives

| | |
| --- | --- |
| [`CONTEXT.md`](CONTEXT.md) | The glossary. The project's vocabulary, and the words it deliberately avoids. |
| [`docs/adr/`](docs/adr/) | Architecture decisions: the context, the options weighed, and what each choice costs. Append-only. |
| [`docs/threat-model.md`](docs/threat-model.md) | What "private" actually claims, and against whom. |
| Linear, team `Personal Assistant` | The live map of open questions, and the reasoning behind every decision already made. |
| [`Makefile`](Makefile) | Getting a model serving on your own hardware, and running the backend, the clients and the evaluations against it. |

The glossary is the place to start. The terms in it are opinionated on purpose: where several words exist for the same thing, one is chosen and the others are listed as ones to avoid. Drifting to a synonym usually means drifting to a different concept.

## 🛠️ Getting the machine ready

Sovereignty means the model runs on your hardware, so the first step is having one serving locally. The `Makefile` supports two machines and picks the path from the platform:

- **Apple Silicon Mac** (Darwin/arm64): oMLX serves MLX models.
- **Linux desktop with an NVIDIA GPU** (Arch-based such as CachyOS): llama.cpp's `llama-server` serves GGUF models with CUDA. Elsewhere on Linux, `install.sh` installs the packages with apt or dnf and runs `make llama-server`, which builds for the CPU when no `nvcc` is found.

```
make setup    # the model server
make serve    # asks which model to fetch, then serves 127.0.0.1:8000
```

Weights live in `~/models`, shared across projects rather than per repo. Override that with `MODEL_DIR`, and the port with `MODEL_PORT`. Each model is its own directory directly under `MODEL_DIR`; the server does not look any deeper, so a model nested inside a further folder will not be found.

The question `make serve` asks is about what to *download*: it lists what is already on disk alongside what can be fetched, asks once, and remembers the answer in `.model`. `make forget-model` clears it, `make models` shows the same list without serving, and `make help` lists the rest.

On the Mac, oMLX serves **every** model in that directory and the backend names the one in `.model` per request. The Model control in the Sessions panel lists them and switches the model the backend names, until the backend restarts ([ADR-0024](docs/adr/0024-the-user-switches-the-chat-model-among-the-models-the-model-server-serves.md)).

On Linux, `make setup` installs the build tools, CUDA and the `hf` CLI with `pacman` and `pipx`. It then builds `llama-server` from a pinned llama.cpp release tag into `vendor/`. `llama-server` serves only the model in `.model`. Building the backend on Linux also needs the OpenSSL headers, which SQLCipher links against (`libssl-dev` on Debian and Ubuntu, `openssl-devel` on Fedora; Arch ships them in `openssl`). On a Mac, SQLCipher uses CommonCrypto.

The default Linux model is Gemma 4 26B-A4B, a mixture-of-experts model. Its attention and shared tensors go on the GPU. Its expert tensors go on the CPU, so it fits in 12 GB of VRAM. Tune the server with `LLAMA_N_CPU_MOE`, `LLAMA_CTX`, `LLAMA_KV_TYPE`, `LLAMA_THREADS` and `CUDA_ARCH`. The defaults suit an RTX 4070 and a Ryzen 7 7800X3D.

## ▶️ Running the assistant

The backend needs Rust 1.99 or newer (`rust-toolchain.toml` asks rustup for the stable channel) and a C compiler (SQLite and sqlite-vec are compiled in). The quickest way to run everything is one command after `make setup`:

```
make dev       # the model server, the dev backend on :8090 and the client on :5173
```

Or run each part in its own terminal, after `make serve`:

```
make backend                  # dev backend on :8090, talks to oMLX (Mac) or llama-server (Linux)
cd client && npm run dev      # client on :5173, proxies /messages, /sessions, /approvals, /disclosures, /audit, /notebook and /models to :8090
```

`make backend` picks the engine from the platform, as `make serve` does, and on the Mac names the model in `.model`. It builds the Gmail Connector next to the backend and starts the backend from the repository root. It is for development: it listens on 8090, keeps its database in `dev.db` at the repository root (git-ignored) and writes the Notebook to `dev-notebook/` (`DEV_NOTEBOOK_PATH` moves it), so test conversations never mix with yours.

### 🗣️ Your own assistant

Run the assistant you actually talk to apart from the one you develop, so a coding agent working in the repository never comes across your conversations:

```
make assistant    # release build on :8080, encrypted database in ~/.local/share/personal-assistant/
```

Open `http://127.0.0.1:8080`, or point a client at it with `BACKEND_URL=http://127.0.0.1:8080 npm run dev` or `PA_BACKEND_URL=http://127.0.0.1:8080 make tui`. `ASSISTANT_DATA` moves the data folder. The Notebook is the configured one, `~/vaults/assistant` by default. On its first start `make assistant` moves a database an older checkout kept in the repository (`personal-assistant.db`, `rust/personal-assistant.db` or the Kotlin `server/build/personal-assistant.sqlite`) to the data folder, and warns about any copy left behind. `.claude/settings.json` denies Claude Code reads of the data folder, of the key folder and of any `personal-assistant.db`.

The database is encrypted with SQLCipher ([ADR-0030](docs/adr/0030-the-users-own-database-is-encrypted-with-sqlcipher.md)). On a Mac its key is a random 32-byte key in your login Keychain (service `community.flock.personal-assistant`, account `database-key`); `make assistant` rebuilds the backend, so after a change macOS asks once whether `personal-assistant` may read it: choose Always Allow. On Linux the key is in `~/.config/personal-assistant/database.key` (`ASSISTANT_KEY_FILE` moves it), readable by you alone. The first start creates the key and encrypts a plain database it finds in the data folder in place: it writes an encrypted copy, checks that every table has the same rows, and only then replaces the plain file. `dev.db` stays plain, and `make backend` refuses to open an encrypted file.

**Without the key your data cannot be read.** Save a copy of the key in your password manager: `security find-generic-password -s community.flock.personal-assistant -a database-key -w` on a Mac (it asks for your permission), or the key file on Linux. The database file is safe to back up anywhere; keep the key apart from it. A Time Machine backup holds both the file and your login Keychain, so a restore to the same account opens it. To open the file by hand, use `sqlcipher` with `PRAGMA key = "x'<key>'";`. A process that runs as you can still call the API on 8080 or ask for the key, so the encryption protects copies of the file, not your running account.

### ⚙️ Configuration

Every setting has a default. To change one, copy `config.example.toml` to `config.toml` at the repository root (not committed), or set the matching environment variable: `PA_PORT`, `PA_DB_PATH`, `PA_DB_ENCRYPTION`, `PA_DB_KEY_FILE`, `PA_ENGINE`, `PA_MODEL_URL`, `PA_MODEL`, `PA_EMBEDDING_URL`, `PA_EMBEDDING_MODEL`, `NOTEBOOK_PATH`, `PA_GMAIL_ENABLED`. Secrets come from the environment only: `LLAMA_API_KEY` or `OMLX_API_KEY`, `CALENDAR_ICS_URL` and the three `GMAIL_*` values. `make backend` and `make dev` load `.env` from the repository root first, so that is the place for them.

### 📅 Calendar

To give the assistant your calendar, set `CALENDAR_ICS_URL` to the calendar's secret address: in Google Calendar, Settings, your calendar, "Secret address in iCal format". Anyone with that address reads the whole calendar, so keep it out of committed files. The backend reads it at most once every 5 minutes and shows the model the next 7 days on every turn ([ADR-0023](docs/adr/0023-the-calendar-is-read-from-its-secret-ics-address-into-the-current-message.md)). Without it, the calendar is off.

### 📧 Gmail

The Gmail Connector is off by default ([ADR-0022](docs/adr/0022-gmail-is-a-bundled-mcp-connector-with-read-only-access.md)). To turn it on:

1. In Google Cloud Console, create an OAuth client of type "Desktop app" for the Gmail API. Copy `.env.example` to `.env` and put the client ID and secret in it.
2. Run `make gmail-consent`. It prints a URL to open, takes the redirect on a loopback port and prints the refresh token. It writes no files.
3. Put `GMAIL_REFRESH_TOKEN` in `.env`. From then on `make backend` and `make dev` start the backend with the Connector on.

Nothing reaches Gmail until you allow it: the model asks, and you answer the Approval in the client ([ADR-0020](docs/adr/0020-every-outbound-call-goes-through-one-port-with-approval-and-disclosure.md)).

### 🧪 Tests

```
make check                    # the workspace: cargo fmt --check, clippy -D warnings, cargo test (what CI runs)
cd client && npm run check    # the client: types, unit tests, build
cd client && npm run e2e      # the client against an in-process fake backend
cd client && npm run e2e:real # the client, the Rust backend, a stub model server and a fake Gmail
```

`FAKE_BACKEND=1 npm run dev` replaces the backend with the same in-process fake. The evaluations run against the model server you serve: `make eval-sparring`, `make eval-extraction` and the others in [`crates/README.md`](crates/README.md#evaluations). They measure and do not fail; commit the rows they append to `crates/eval/results/`.

### 💻 Running the TUI

At a desk, the terminal client is the other way in ([ADR-0026](docs/adr/0026-a-terminal-client-speaks-the-same-http-contract.md)). It speaks the same HTTP contract as the PWA, so it needs the backend running and nothing else. It is the `pa-tui` crate of the workspace.

```
make tui    # builds crates/tui and opens a Session against the dev backend on :8090
```

`PA_BACKEND_URL` points it at another backend. Replies stream while the model writes them over an `http://` URL; over `https://` they arrive when stored. `/help` lists the commands: `/sessions` (or Ctrl+O) returns to an open Session, `/new` opens one, `/close` closes the one on screen, and `/notebook` and `/audit` show the Notebook and the Audit Export, read-only. There is no Capture Buffer: a Message the backend does not acknowledge goes back into the prompt.

### 🖥️ The desktop app

A desktop app for macOS and Linux runs the model server and your own assistant from this checkout and shows the client in its own window ([ADR-0029](docs/adr/0029-a-macos-desktop-app-runs-the-stack-from-a-checkout.md), [ADR-0030](docs/adr/0030-the-desktop-app-also-runs-on-linux.md)). It needs a chosen model, so run `make serve` once first.

```
make desktop    # builds the release backend, the client and the app (installs tauri-cli once)
open "desktop/src-tauri/target/release/bundle/macos/Personal Assistant.app"
```

Copy the app to `/Applications` to keep it in the Dock. At start it shows a status view while it starts the model server, your own assistant (`make assistant`) on :8080 and the built client on :4173; whatever already answers on one of those ports is used instead, and the client is rebuilt first when its sources changed. Links to other sites open in your browser. Quitting the app stops what it started. The Assistant menu has Restart, Update (`git pull`, a release build of the backend, the Gmail Connector and the client, then a restart) and Open Log. The client's header has one button for the app: Update when the checkout's upstream has new commits (the app fetches every 30 minutes), else Restart, which quits and opens the app again. The app finds the checkout it was built from; `repo_path` in `~/Library/Application Support/community.flock.personal-assistant/config.toml` points it at another. `make desktop-dev` runs it from its sources.

On Linux (tested on CachyOS with Hyprland and an NVIDIA GPU), the first time:

```
sudo pacman -S --needed webkit2gtk-4.1   # the WebView; apt: libwebkit2gtk-4.1-dev, dnf: webkit2gtk4.1-devel
make serve              # once, in a terminal: choose and fetch a model (writes .model), then Ctrl+C
make desktop-install    # builds the client and the app (installs tauri-cli once),
                        # then adds "Personal Assistant" to the application launcher
```

Start it from the launcher, or run `desktop/src-tauri/target/release/pa-desktop`. The first start compiles the
release backend, so the status view shows `make assistant` for a few minutes. The launcher entry is
`~/.local/share/applications/personal-assistant.desktop` and points at the binary in this checkout, so `make desktop`
updates it. The log is `~/.local/share/community.flock.personal-assistant/logs/stack.log` and the config file is
`~/.config/community.flock.personal-assistant/config.toml`. If the window stays empty on an NVIDIA GPU, start it with
`WEBKIT_DISABLE_DMABUF_RENDERER=1`.

### 📓 The Notebook

The Notebook is a wiki the model writes from what you tell it, kept in `~/vaults/assistant` by default on macOS and Linux ([ADR-0025](docs/adr/0025-the-notebook-is-a-wiki-the-model-writes.md), [ADR-0028](docs/adr/0028-the-notebook-folder-defaults-to-vaults-assistant.md)). The folder and its subdirectories are created at startup. Its pages are plain markdown, readable in any editor. To use a different folder, set `NOTEBOOK_PATH` or `notebook.path` in `config.toml`. To turn the Notebook off, set `NOTEBOOK_PATH=` empty.

The backend writes `index.md`, `log.md`, `About you.md`, `Threads/`, `Lexicon/` and `Relations/`. After each Extraction, when a Session closes and when a Fact is erased, the model writes again each page whose Facts changed. An erased Fact is gone from every page when Erase returns.

You can edit a page. At the next update the backend reads your edit back as a Message in that day's Notebook edits Session, the assistant answers it, and what the edit states becomes Facts through Extraction. The next version of the page keeps your edit. Each page carries `owned-by: personal-assistant` in its frontmatter; the backend writes and deletes only those pages, so your own notes are left alone. Remove that line from a page and it is yours.

To browse in Obsidian, choose "Open folder as vault" on `~/vaults/assistant`, or point `NOTEBOOK_PATH` at a folder inside a vault you already use.

### 📲 Installing on a phone

The installed app needs HTTPS. Serve the build on the tailnet with a MagicDNS certificate:

```
cd client && npm run build && BACKEND_URL=http://127.0.0.1:8080 npm run preview   # build on :4173, proxies to your own assistant
tailscale serve --bg 4173                        # https://<machine>.<tailnet>.ts.net
```

The backend, the dev server and the preview listen on loopback only, so `tailscale serve` is the only way in from another device; the backend has no authentication of its own. Enable HTTPS certificates for the tailnet in the Tailscale admin console first. Open the `ts.net` URL on the phone. Use "Add to Home Screen" in Safari, or "Install app" in Chrome. A service worker caches the app shell, so the app opens while the laptop sleeps.

### 🎙️ Voice notes from the side button (Android)

A small Android app in [`android/`](android/) records a Braindump from the phone's side button, also while the phone is asleep and locked ([ADR-0034](docs/adr/0034-an-android-app-records-voice-notes-and-the-laptop-transcribes-them.md)). Press to start, speak, press again to stop. The phone buzzes once when it starts and twice when it stops. The voice note waits on the phone until the laptop is reachable; the laptop transcribes it with Whisper and the assistant lists your thoughts back in a new Session. The audio is deleted from the phone then, and is never stored on the laptop.

On the laptop, next to `make serve` and your assistant:

```
brew install whisper-cpp     # once; other platforms: build whisper.cpp's whisper-server
make whisper                 # fetches the Whisper model the first time (1.6 GB), then serves on :8002
```

The route `/voice-notes` must be reachable from the phone: the `tailscale serve` set-up above proxies it.

Build and install the app with the phone on USB and USB debugging on. This needs the Android SDK and a JDK 17 or later:

```
make android-install
```

On the phone:

1. Open **Braindump** once, unlocked. Allow the microphone and notifications, and enter the address of the assistant: the `https://<machine>.<tailnet>.ts.net` URL.
2. Bind the side button, one of:
   - **Double press:** Settings → Advanced features → Side button → Double press → Open app → Braindump.
   - **Press and hold:** make Braindump the digital assistant app (Settings → Apps → Choose default apps → Digital assistant app), then Settings → Advanced features → Side button → Press and hold → Digital assistant. Braindump then takes the place of Gemini or Bixby on that gesture.
3. Tailscale must be on for a voice note to leave the phone. Until then it waits.

Opening the app always starts a recording, so that the button works without a look at the screen. Tap Discard for one you did not mean.

## 🧭 How this is being built

**Decide before building.** Questions are worked one at a time on a wayfinding map in Linear, each resolved with its reasoning recorded. Decisions that are hard to reverse become ADRs.

**Tracer bullets.** The first version is the thinnest slice that pierces every layer (capture through Recall through conversation) rather than one layer built well. Feedback early beats completeness.

**Hexagonal.** The domain stays free of adapters. Notably, context assembly is domain logic: choosing what the assistant knows at a given turn, and how it is worded, is not something a framework gets to decide for us.

**Built for someone else, eventually.** Every shortcut taken for the first version is labelled at the time as throwaway or foundation. Nobody remembers afterwards.

## 📍 Status

Slices 0, 1 and 1b of [the tracer bullet](docs/spec/v0-tracer-bullet.md) are built, and parts of the later slices:

- ✅ Sessions and Facts are stored in SQLite and survive a restart. The backend applies the versioned migrations itself at start ([ADR-0016](docs/adr/0016-flyway-migrates-the-sqlite-schema.md), [ADR-0027](docs/adr/0027-rust-for-the-backend.md)).
- ✅ Extraction writes Facts after each reply, and Recall finds them before the next one, by keyword and by embedding ([ADR-0015](docs/adr/0015-recall-runs-before-the-reply-and-extraction-after-it.md), [ADR-0017](docs/adr/0017-recall-merges-vector-and-keyword-search.md)).
- ✅ Context Assembly builds what the model sees at each turn ([spec](docs/spec/context-assembly.md)). Onboarding starts the Fact store with a seed ([spec](docs/spec/onboarding.md)).
- ✅ Consolidation writes Thread summaries.
- ✅ Braindump: the assistant records loose thoughts and lists back what it understood, without Sparring. It infers the mode from a Message, or you switch it on for a Message in the client.
- ✅ Approvals and Disclosures: every outbound call goes through one port, asks first, and is disclosed under the reply that caused it ([ADR-0020](docs/adr/0020-every-outbound-call-goes-through-one-port-with-approval-and-disclosure.md)).
- ✅ Blocked Calls: the backend's HTTP clients reach only the configured model servers and calendar host, and a tool call to a tool that is not on offer is refused. Each attempt is stored for you to read at `/blocked-calls`, and `make serve` runs the model server offline ([ADR-0031](docs/adr/0031-outbound-calls-nothing-the-user-allowed-are-blocked-and-recorded.md)). The threat model says how to firewall the model server process itself.
- ✅ The Gmail Connector, a bundled MCP program the model may call for Lookups and label changes, behind those Approvals ([ADR-0021](docs/adr/0021-the-sparring-model-may-call-connector-tools.md), [ADR-0022](docs/adr/0022-gmail-is-a-bundled-mcp-connector-with-read-only-access.md)).
- ✅ The calendar, read from its secret ICS address into the current Message ([ADR-0023](docs/adr/0023-the-calendar-is-read-from-its-secret-ics-address-into-the-current-message.md)).
- ✅ The model switcher, among the models the model server serves ([ADR-0024](docs/adr/0024-the-user-switches-the-chat-model-among-the-models-the-model-server-serves.md)).
- ✅ The model keeps the Notebook as a wiki in `~/vaults/assistant` (or any folder), and reads your edits back ([ADR-0025](docs/adr/0025-the-notebook-is-a-wiki-the-model-writes.md), [ADR-0028](docs/adr/0028-the-notebook-folder-defaults-to-vaults-assistant.md)).
- ✅ The phone captures while the laptop sleeps, and replies stream while the model writes them ([spec](docs/spec/streaming.md)).
- ✅ The terminal client speaks the same HTTP contract as the PWA ([ADR-0026](docs/adr/0026-a-terminal-client-speaks-the-same-http-contract.md)).
- ✅ Privacy Status in the client lists the "always" Approvals, each one revocable, and every Disclosure, each one erasable.
- ✅ Erase of a Fact: say what should be gone in your own words, with `/erase what I said about Mary` in the composer or in the Erase view. The find step lists the matching Facts, superseded ones included, and nothing is destroyed until you select Facts and confirm them in the client ([ADR-0013](docs/adr/0013-erase-is-requested-in-a-session-and-confirmed-outside-the-model.md)). The Fact, its full-text entry and its embedding go, and the Thread summaries and Notebook pages made from it are written again, before Erase returns ([ADR-0001](docs/adr/0001-erasure-path-in-a-bitemporal-store.md)).
- ✅ People: the Erase view lists every person the assistant holds Facts about, with how many Facts and the names you linked to them. Rename a misheard name and keep its Facts, undo a link you did not mean, or erase a person with every Fact about them after you confirm the exact list ([ADR-0033](docs/adr/0033-the-user-renames-unlinks-and-erases-a-relation-in-the-client.md)).

Not built yet:

- 🚧 Erase of the Message a Fact came from ([ADR-0001](docs/adr/0001-erasure-path-in-a-bitemporal-store.md)). Until it is built, the threat model does not claim that what you erase is destroyed.
- 🚧 The erase confirmation of a person does not list the Facts about you that mention them yet ([ADR-0033](docs/adr/0033-the-user-renames-unlinks-and-erases-a-relation-in-the-client.md)).
- 🚧 Blocked Calls in Privacy Status and the Audit Export ([ADR-0031](docs/adr/0031-outbound-calls-nothing-the-user-allowed-are-blocked-and-recorded.md)).
- 🚧 The count of pending captures in Privacy Status ([ADR-0010](docs/adr/0010-the-capture-buffer-drains-in-the-foreground.md)).

Local inference is scripted; the map is being worked, and the glossary, threat model and ADRs grow as questions close.
