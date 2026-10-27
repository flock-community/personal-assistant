# Personal Assistant

A personal assistant you can spar with — one that remembers what you concluded last time, and that you can trust with the things worth sparring about.

**Slices 0, 1 and 1b of [the tracer bullet](docs/spec/v0-tracer-bullet.md) are built**: the client, the backend and a local model are connected end to end, Sessions are stored, and Facts extracted from one Session are recalled in the next. Alongside the code the repository holds the thinking — a glossary, a threat model, and the decisions made so far. It is still in the wayfinding phase, where open questions are answered one at a time before the code that rests on them is written.

## What it is

You say something — into a phone, on a walk, at a desk. The assistant takes it in, argues with you about it, and keeps what you landed on. Weeks later, when the subject comes back, the conversation opens already grounded in where you left it.

Two properties are load-bearing, and everything else bends around them:

**Sovereign.** Your data exists in readable form only under your own custody. The model runs on your hardware. This is not a privacy posture but a claim the system is held to — see [the threat model](docs/threat-model.md) for what is claimed today and, just as importantly, what is *not yet claimed*.

**At-hand.** Thought to captured, in seconds, from wherever you are. An assistant you have to sit down and open is one you will not use for the things worth capturing.

The first version runs its backend on a laptop, which sleeps. Captures survive that and are answered when it wakes ([ADR-0011](docs/adr/0011-captures-are-answered-when-the-backend-wakes.md)), but anyone who wants the assistant to be at-hand as described should run the backend on hardware that stays awake. That is a recommendation, not a requirement.

Sovereignty is what licenses the depth of input that makes the assistant worth having. You will only tell it the things that let it know you *because* it is yours.

## Architecture (v0)

![v0 architecture: mobile client over Tailscale to the web adapter, Kotlin hexagon core, egress chokepoint to a local model, bitemporal fact store](docs/architecture-v0.webp)

To watch it work, open **Architecture** in the Sessions panel. A miniature of the topology lights each arrow while the step that crosses it runs: Recall, Context Assembly, the model call, a Connector or calendar read, the Fact writes. It reads a telemetry stream of step names, identifiers, counts and timings, never text. See [`docs/live-architecture.md`](docs/live-architecture.md).

## Where the thinking lives

| | |
| --- | --- |
| [`CONTEXT.md`](CONTEXT.md) | The glossary. The project's vocabulary, and the words it deliberately avoids. |
| [`docs/adr/`](docs/adr/) | Architecture decisions — the context, the options weighed, and what each choice costs. Append-only. |
| [`docs/threat-model.md`](docs/threat-model.md) | What "private" actually claims, and against whom. |
| Linear — team `Personal Assistant` | The live map of open questions, and the reasoning behind every decision already made. |
| [`Makefile`](Makefile) | The one piece of machinery so far: getting a model serving on your own hardware. |

The glossary is the place to start. The terms in it are opinionated on purpose: where several words exist for the same thing, one is chosen and the others are listed as ones to avoid. Drifting to a synonym usually means drifting to a different concept.

## Getting the machine ready

Sovereignty means the model runs on your hardware, so the first step is having one serving locally. The `Makefile` supports two machines and picks the path from the platform:

- **Apple Silicon Mac** (Darwin/arm64): oMLX serves MLX models.
- **Linux desktop with an NVIDIA GPU** (Linux/x86_64, Arch-based such as CachyOS): llama.cpp's `llama-server` serves GGUF models with CUDA.

```
make setup    # the model server and sqlite-vec
make serve    # asks which model to fetch, then serves 127.0.0.1:8000
```

Weights live in `~/models`, shared across projects rather than per-repo — override with `MODEL_DIR`, and the port with `MODEL_PORT`. Each model is its own directory directly under `MODEL_DIR`; the server does not look any deeper, so a model nested inside a further folder will not be found.

The question `make serve` asks is about what to *download*: it lists what is already on disk alongside what can be fetched, asks once, and remembers the answer in `.model`. `make forget-model` clears it, `make models` shows the same list without serving, and `make help` lists the rest.

On the Mac, oMLX serves **every** model in that directory and the backend names the one in `.model` per request. The Model control in the Sessions panel lists them and switches the model the backend names, until the backend restarts ([ADR-0024](docs/adr/0024-the-user-switches-the-chat-model-among-the-models-the-model-server-serves.md)).

On Linux, `make setup` installs the build tools, CUDA and the `hf` CLI with `pacman` and `pipx`. It then builds `llama-server` from a pinned llama.cpp release tag into `vendor/`. `llama-server` serves only the model in `.model`.

The default Linux model is Gemma 4 26B-A4B, a mixture-of-experts model. Its attention and shared tensors go on the GPU. Its expert tensors go on the CPU, so it fits in 12 GB of VRAM. Tune the server with `LLAMA_N_CPU_MOE`, `LLAMA_CTX`, `LLAMA_KV_TYPE`, `LLAMA_THREADS` and `CUDA_ARCH`. The defaults suit an RTX 4070 and a Ryzen 7 7800X3D.

## Running the assistant

Run each command in its own terminal, after `make serve`:

```
cd server && ./gradlew bootRun    # backend on :8080, talks to oMLX (Mac) or llama-server (Linux)
cd client && npm run dev          # client on :5173, proxies the API and /telemetry to :8080
```

To give the assistant your calendar, set `CALENDAR_ICS_URL` before `./gradlew bootRun` to the calendar's secret address: in Google Calendar, Settings, your calendar, "Secret address in iCal format". Anyone with that address reads the whole calendar, so keep it out of committed files. The backend reads it at most once every 5 minutes and shows the model the next 7 days on every turn ([ADR-0023](docs/adr/0023-the-calendar-is-read-from-its-secret-ics-address-into-the-current-message.md)). Without it, the calendar is off.

`FAKE_BACKEND=1 npm run dev` replaces the backend with an in-process fake. `npm run e2e` uses the fake. `npm run e2e:real` runs the real backend against a stub model server.

### Running the TUI

At a desk, the terminal client is the other way in ([ADR-0026](docs/adr/0026-a-terminal-client-speaks-the-same-http-contract.md)). It speaks the same HTTP contract as the PWA, so it needs the backend running and nothing else. It needs a Rust toolchain.

```
make tui    # builds tui/ and opens a Session against the backend on :8080
```

`PA_BACKEND_URL` points it at another backend. Replies stream while the model writes them over an `http://` URL; over `https://` they arrive when stored. `/help` lists the commands: `/sessions` (or Ctrl+O) returns to an open Session, `/new` opens one, `/close` closes the one on screen, and `/notebook` and `/audit` show the Notebook and the Audit Export, read-only. There is no Capture Buffer: a Message the backend does not acknowledge goes back into the prompt.

### The Notebook in Obsidian

The Notebook is a wiki the model writes from what you tell it, kept in a folder that Obsidian opens as a vault ([ADR-0025](docs/adr/0025-the-notebook-is-a-wiki-the-model-writes.md)). Set the folder before you start the backend:

```
NOTEBOOK_PATH=~/vaults/notebook ./gradlew bootRun    # or notebook.path in application.yml
```

In Obsidian, choose "Open folder as vault" and pick that folder, or point the path at a folder inside a vault you already use. The backend writes `index.md`, `log.md`, `About you.md`, `Threads/`, `Lexicon/` and `Relations/`. After each Extraction, when a Session closes and when a Fact is erased, the model writes again each page whose Facts changed. An erased Fact is gone from every page when Erase returns.

You can edit a page. At the next update the backend reads your edit back as a Message in that day's Notebook edits Session, the assistant answers it, and what the edit states becomes Facts through Extraction. The next version of the page keeps your edit. Each page carries `owned-by: personal-assistant` in its frontmatter; the backend writes and deletes only those pages, so your own notes and the `.obsidian` settings are left alone. Remove that line from a page and it is yours. Leave the path unset and the Notebook is off.

### Installing on a phone

The installed app needs HTTPS. Serve the build on the tailnet with a MagicDNS certificate:

```
cd client && npm run build && npm run preview   # build on :4173, proxies the API and /telemetry to :8080
tailscale serve --bg 4173                        # https://<machine>.<tailnet>.ts.net
```

The backend, the dev server and the preview listen on loopback only, so `tailscale serve` is the only way in from another device; the backend has no authentication of its own. Enable HTTPS certificates for the tailnet in the Tailscale admin console first. Open the `ts.net` URL on the phone. Use "Add to Home Screen" in Safari, or "Install app" in Chrome. A service worker caches the app shell, so the app opens while the laptop sleeps.

## How this is being built

**Decide before building.** Questions are worked one at a time on a wayfinding map in Linear, each resolved with its reasoning recorded. Decisions that are hard to reverse become ADRs.

**Tracer bullets.** The first version is the thinnest slice that pierces every layer — capture through Recall through conversation — rather than one layer built well. Feedback early beats completeness.

**Hexagonal.** The domain stays free of adapters. Notably, context assembly is domain logic: choosing what the assistant knows at a given turn, and how it is worded, is not something a framework gets to decide for us.

**Built for someone else, eventually.** Every shortcut taken for the first version is labelled at the time as throwaway or foundation. Nobody remembers afterwards.

## Status

Slices 0, 1 and 1b of [the tracer bullet](docs/spec/v0-tracer-bullet.md) are built, and parts of the later slices:

- Sessions and Facts are stored in SQLite and survive a restart. Flyway migrates the schema ([ADR-0016](docs/adr/0016-flyway-migrates-the-sqlite-schema.md)).
- Extraction writes Facts after each reply, and Recall finds them before the next one, by keyword and by embedding ([ADR-0015](docs/adr/0015-recall-runs-before-the-reply-and-extraction-after-it.md), [ADR-0017](docs/adr/0017-recall-merges-vector-and-keyword-search.md)).
- Context Assembly builds what the model sees at each turn ([spec](docs/spec/context-assembly.md)). Onboarding starts the Fact store with a seed ([spec](docs/spec/onboarding.md)).
- Consolidation writes Thread summaries.
- The model keeps the Notebook as a wiki in an Obsidian vault, and reads your edits back ([ADR-0025](docs/adr/0025-the-notebook-is-a-wiki-the-model-writes.md)).
- The phone captures while the laptop sleeps, and replies stream while the model writes them ([spec](docs/spec/streaming.md)).

Not built yet: Erase as something the user can request ([ADR-0013](docs/adr/0013-erase-is-requested-in-a-session-and-confirmed-outside-the-model.md); the backend path exists, per [ADR-0001](docs/adr/0001-erasure-path-in-a-bitemporal-store.md)) and Privacy Status. Local inference is scripted; the map is being worked, and the glossary, threat model and ADRs grow as questions close.
