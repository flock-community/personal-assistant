# The Notebook becomes an LLM wiki in OKF

## Context

- ADR 0008 makes the Notebook a projection over Facts. The Notebook is computed on read, and a file edit has no effect.
- The Audit Export renders every Session, Thread and Subject as linked Markdown pages on read.
- The user wants to open, read and edit the model of the user in Obsidian.
- The LLM wiki pattern keeps knowledge as a folder of Markdown pages, with an index and a log.
- The Open Knowledge Format (OKF) v0.1 specifies this pattern (https://okf.md/spec/).
- OKF gives each page YAML frontmatter with a required `type` field.
- OKF reserves `index.md` for the list of pages and `log.md` for the change history.

## Decision

The assistant keeps a Wiki: a folder of OKF concept documents that Obsidian opens as a vault. The configuration key `wiki.root` names the folder. The folder can be an existing vault. The backend creates the folder when it does not exist. The Wiki replaces the Notebook and the Audit Export.

## Why

- The user can read and edit the Wiki with any Markdown editor, and with Obsidian in particular.
- OKF is an open format. Other agents can read the same folder.
- The index gives a search that reads one file. The search does not read each page.

## Rules

- **Write.** A write replaces the file and keeps the frontmatter keys that the user added. It rebuilds `index.md` from the frontmatter of all pages, and adds one line to `log.md`.
- **Read.** A file without a `type` in its frontmatter is not an entry.
- **Search.** A search matches every word of the query against the type, title and description in `index.md`.
- **Paths.** A path must stay under the root, end in `.md`, and must not be `index.md` or `log.md`.
- **Erase.** An entry that the backend derives from Facts is written again from the remaining Facts after an Erase.

## Considered options

- **Keep ADR 0008.** Rejected. The user cannot edit a projection.
- **Obsidian-only format with `[[wikilinks]]`.** Rejected. Other tools do not read wikilinks. OKF links are standard Markdown links, and Obsidian reads them.
- **Search in a SQLite full-text index.** Rejected for now. The index file is enough at the size of one user's Wiki.

## Consequences

- This ADR supersedes ADR 0008 when the Notebook and the Audit Export are removed.
- Until then, both exist. The Wiki has an adapter and configuration, and no Fact reaches the Wiki yet.
- A page that the user adds by hand appears in `index.md` after the next write.
- The Wiki is a second place that holds Personal Data. The Erase rule above must hold before Facts reach the Wiki.
- A user edit to an entry that the backend derives from Facts is lost at the next write of that entry. Open this decision again when edits must flow back into Recall.
