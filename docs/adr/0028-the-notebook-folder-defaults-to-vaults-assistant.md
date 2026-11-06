# The Notebook folder defaults to ~/vaults/assistant on macOS and Linux

Amends ADR 0025.

## Context

- ADR 0025 requires the user to set `notebook.path` before the Notebook is on. The Notebook is off by default.
- On macOS and Linux, `~/vaults/assistant` is a safe default: it is under the user's home directory, it does not conflict with existing tools, and it works without an Obsidian installation.
- The folder may not exist yet. The backend must create it and its subdirectories at startup.
- The user must be able to turn the Notebook off. Setting `path = ""` in `config.toml` or `NOTEBOOK_PATH=` empty in the environment must disable it.
- Obsidian is optional. The pages are plain markdown and readable in any editor.

## Decision

On macOS and Linux (`cfg(unix)`), the default `notebook.path` is `~/vaults/assistant`. On other platforms the default is blank, keeping the Notebook off. At startup, when the Notebook is on, the backend creates the root folder, its `Threads/`, `Lexicon/` and `Relations/` subdirectories, and writes `index.md` and `log.md` if they do not exist. It never overwrites existing files. A failure to create the folder logs a warning and does not stop the backend. Setting `path = ""` or `NOTEBOOK_PATH=` empty turns the Notebook off.

## Why

- The Notebook works out of the box without manual configuration on the two supported platforms.
- `~/vaults/assistant` does not collide with the user's own notes unless they already have a folder with that name.
- Creating the folder at startup means the user can open it in Obsidian (or any editor) immediately after the first run, before any pages are written.
- A warning on creation failure matches how other Notebook errors are handled (ADR 0025): the assistant keeps running.
- Keeping `path = ""` as the opt-out preserves the existing mechanism from ADR 0025.

## Considered options

- **Keep the Notebook off by default.** Rejected. The user has to discover and set the path; the Notebook is a core feature and should be on.
- **Create the folder only on first write.** Rejected. The user cannot open the folder in Obsidian until a page is written, which requires at least one Session with Extraction.
- **Fail to start when folder creation fails.** Rejected. A read-only filesystem or a missing parent should not prevent the backend from running.

## Consequences

- A fresh install creates `~/vaults/assistant/` and its subdirectories at first start.
- Users who do not want the Notebook must set `path = ""` or `NOTEBOOK_PATH=` empty.
- The `config.example.toml` default for `notebook.path` is now `~/vaults/assistant`.
- On platforms other than macOS and Linux, the Notebook remains off by default.
