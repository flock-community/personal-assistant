# The backend keeps a Notebook export in a folder that the user opens in Obsidian

## Context

- The Notebook is a projection over Facts, computed on read (ADR 0008). Its pages are templates over `asserted` and
  `confirmed` Facts: one per Thread, one per Relation, a Lexicon page per Thread, and the Session log.
- ADR 0008 names a markdown folder that the same renderer writes, regenerated wholesale and never merged.
- The user wants to read the Notebook in Obsidian, as linked pages, next to their own notes in the same vault.
- Obsidian reads a folder of markdown files. It links pages with `[[path|title]]`, reads YAML frontmatter as
  properties, and keeps its settings in `.obsidian`.
- Erase destroys a Fact and everything made from it (ADR 0001). A file that still holds an erased Fact breaks that
  claim for every file the backend wrote.
- Configuration is in `application.yml` (ADR 0018).

## Decision

The backend renders the Notebook to a folder that `notebook.export.path` names, and keeps it current. It renders the
folder at start, after an Extraction that changed Facts or the Thread of a Session, after a Session closes, and before
Erase returns. The export is one-way: the backend never reads the folder back. A pure function turns the Notebook
pages into files with frontmatter. An adapter writes them to the folder. Each written file carries the frontmatter
line `owned-by: personal-assistant`. The adapter writes and deletes only files that carry that line. It deletes each
owned file that the latest render does not contain. When `notebook.export.path` is blank, the backend writes nothing.

## Why

- The renderer exists for the Notebook. The export adds frontmatter and a writer, and no second store.
- A render that deletes the owned files it no longer contains removes an erased Fact from the folder. Erase waits for
  the render, so the folder holds no erased Fact when Erase returns.
- The marker lets the user keep their own notes and the `.obsidian` settings in the same vault. The adapter does not
  need a list of files that it wrote, and a lost list cannot leave a stale page behind.
- A one-way export keeps one place where the user changes what the assistant holds: the Session. Supersede, Correct,
  Erase and Suppress stay verbs the user uses there.

## Considered options

- **A maintenance command that the user runs (ADR 0008).** Rejected. A folder that the user renders by hand keeps an
  erased Fact until the next run, and the user must remember to run it.
- **Read edits in the vault back as Facts.** Rejected. The assistant is the sole author of Recall. An edit would be a
  second write path that needs conflict resolution and a Provenance that the glossary does not have.
- **A manifest of written files instead of a marker.** Rejected. A manifest that is lost or out of date leaves an owned
  page in the folder, and that page can hold an erased Fact.
- **Write into a folder that only the export uses, and delete everything in it.** Rejected. The user cannot keep
  their own notes or the Obsidian settings next to the Notebook.

## Consequences

- An edit to an owned page is overwritten at the next render that changes that page. A page with no change is not
  written again. Each page starts with a notice that says this.
- A file that the user writes at the path of a Notebook page is not overwritten. That page is left out of the folder,
  and the backend logs a count.
- When the user removes the `owned-by` line from a page, that file becomes the user's own note. Erase does not reach
  it.
- Copies that leave the folder are out of reach: Obsidian Sync, Obsidian's file recovery snapshots, git, and backups.
  The threat model lists them under "Erasure of copies you made".
- The export renders no Thread summary and no Inference, because the Notebook renders neither (ADR 0008).
- Suppress is not built. When it is, a suppressed Fact does not render in the Notebook and so leaves the folder at the
  next render.
- Pages use UTC dates, as the Session log does.
- Open this again when the backend serves more than one user, or when the user asks to change Facts from the vault.
