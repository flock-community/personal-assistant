# The assistant merges a sync conflict in the Vault and archives the conflict files

Amends ADR 0037.

## Context

- The user syncs the Vault between devices with Syncthing. When two devices change a note before they sync, Syncthing
  keeps one version as the note and puts each other version next to it as a sync conflict file:
  `2026-11-19.sync-conflict-20261121-095422-Y5QQ2OF.md` next to `2026-11-19.md`. A note can have several.
- The user asked the assistant to merge such files into the note, keep all information and clean up the copies. The
  Vault's tools can read the files, but `write` (ADR 0037) only creates new notes in the writable folder.
- ADR 0037 made `write` unable to change or destroy the user's text. A merge must change a note of the user.
- The model reads the note and each conflict file with `read`, which returns at most 24 kB of a note.

## Decision

The Vault gets a second Outward Act, `resolve_conflict` (`vault_resolve_conflict` for the model). It takes the path of
a note and the merged Markdown text. It acts only on a note that has at least one sync conflict file: a file in the
same folder named `<stem>.sync-conflict-<marker>.<ext>` for the note `<stem>.<ext>`.

- **Before the Approval.** The Vault reads the note and its conflict files and adds the note's current text
  (`previous`) and the paths of the conflict files (`conflicts`) to the arguments. The model's own values for these
  are replaced. A note without conflict files, or a note or conflict file longer than the read limit, is refused, and
  the model is told why. Nothing is asked.
- **The Approval.** Once only, as for `write`. The prompt shows the path, the merged text, the conflict files and the
  previous text. The Disclosure keeps them, so the user can undo the merge by hand.
- **The call.** The Vault reads the note and its conflict files again and refuses, changing nothing, unless they are
  still as approved. It writes the merged text over the note, then moves each conflict file into
  `<writable folder>/Sync conflicts/<the note's folder>/`. It deletes no file and moves no file over another.

Paths are checked as for the other Vault tools: the domain refuses absolute paths, `..` and hidden folders, and the
adapter follows no link on the way to the note, to a conflict file or into the writable folder.

## Why

- The model writes the merge, because only the model can decide which lines of which version to keep. The user sees
  the merge and the old text before anything changes.
- The Vault, not the model, names the conflict files and the previous text. So the prompt shows what the call will
  really change, and the hash of the Approval covers it (ADR 0020).
- A check of the files at the time of the call stops a merge that Syncthing or the user overtook between the prompt
  and the answer.
- The conflict files move to the assistant's own folder. Syncthing stops making them conflicts of the note, Obsidian
  shows the note once, and the user's text stays on disk. The Disclosure keeps the note's old text. Together they
  make the merge reversible.
- A merge of a note the model could read only in part would drop the rest. The read limit is the limit of the merge.

## Considered options

- **A general `edit` tool that writes over any note.** Rejected. It gives the model a way to change any note of the
  user. A merge acts only where Syncthing has left copies, and keeps every version.
- **Delete the conflict files.** Rejected. The user's text would be gone after one Approval.
- **The model names the conflict files.** Rejected. The model could leave one out, or name a note that is not a
  conflict file, and the user would have to check the names.
- **Approval Session or Always.** Rejected. Each merge changes a note of the user; the user reads each one.

## Consequences

- `Connector` gets `prepare`, which may complete the arguments of an Outward Act before the Approval. Only the Vault
  uses it.
- **Erase Everything** (ADR 0041) leaves the merged note and the archived conflict files: they hold the user's text,
  not text the assistant wrote. Their Disclosures are erased, with the previous text.
- A conflict file whose name is already in the archive folder stops the merge. The user moves or renames that file.
- A note longer than 24 kB, or with a conflict file that long, is merged by hand.
