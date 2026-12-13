# The stack runner downloads the model server and a model the user chooses on the status screen

Amends ADR 0079.

## Context

- A packaged app downloads a pinned prebuilt `llama-server` and a model on its first run, and checks each against its
  hash (ADR 0079). It has no `make` and no `hf`.
- llama.cpp publishes its prebuilt Linux binaries under the build tag of a commit (`b12977`), not under the version tag
  of the same commit (`v1.1.1`). It publishes a CPU build and a Vulkan build.
- The Whisper install downloads a model by `curl` from a fixed address, and keeps it only when its size and SHA-256
  match a list (ADR 0068). Hugging Face publishes the size and the SHA-256 of each model file.
- The Makefile holds the llama.cpp catalog: the chat models with their repository, file, vision projector and size, the
  flags measured on a GPU with 12 GB of VRAM, and the embedding model (ADR 0017, ADR 0024).
- The backend does not run before a model server answers. The status screen of the desktop app runs before it.
- The app's config.toml names the model of a packaged app in `model`.

## Decision

In a packaged app, `pa-stack` downloads what the model server needs. A catalog in `pa-stack` pins the archive of each
llama.cpp build, and each file of the Makefile's chat models and of the embedding model, with its size and SHA-256.
When config.toml names no model, the status screen shows the chat models, with the first one that fits the machine
chosen, and a Download button. The choice is written to `model`. At each start `pa-stack` reads `model`, downloads the
files that are not on disk with `curl`, resumes a partial file, and keeps a file only when its size and SHA-256 match.
It takes the Vulkan build when a Vulkan loader and a driver for a GPU are present, else the CPU build. It then starts
`llama-server` in router mode as `make run` does, and the embedding server in the same process group.

## Why

- The status screen is the only screen that runs before the backend.
- `curl` follows the redirects of GitHub and Hugging Face, as in ADR 0068, and resumes a download of several GB.
- A pinned size and hash let `pa-stack` keep only the files that the catalog names.
- The flags of the Makefile fit a GPU with 12 GB of VRAM. On a smaller GPU, or without one, llama-server's `--fit`
  sizes the model.
- One process group stops, and keeps running, both servers with the logic that exists for the model server.

## Considered options

- **The client's Features page downloads the model (ADR 0069).** Rejected. The client needs the backend, and the
  backend needs a model server.
- **llama-server's own download (`-hf`).** Rejected. It does not check a pinned hash, and the model server runs
  offline (ADR 0031).
- **The catalog in a file that a release can change.** Rejected for now. A new model or llama.cpp version comes with
  a release.

## Consequences

- A model fits when its files and 4 GB more fit in the RAM, plus the VRAM when the Vulkan build can use the GPU. When
  no model fits, the smallest one is proposed, and the status screen marks the others as too large.
- The downloads go to `$XDG_DATA_HOME/personal-assistant/llama.cpp/<tag>/` and `models/<name>/`. They reach GitHub and
  Hugging Face outside the Egress Allowlist, as the Whisper install does.
- To change the model, the user edits `model` in config.toml and chooses Restart. A new choice on the status screen
  shows only while no model is set.
- The Vulkan build does not fall back to the CPU build when its driver fails.
- We open this decision again when the client gets a way to change the model of a packaged app, or the catalog must
  change between releases.
