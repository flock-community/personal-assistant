# The assistant changes and trashes the user's Vault notes, with an Approval for each change

Amends ADR 0037 and ADR 0063.
Amended by ADR 0104: a Scheduled Task may merge a sync conflict in which no line is lost under a standing Approval.

## Context

- ADR 0037 lets the assistant read the whole Vault. It writes only new notes, only in its writable folder
  (`Assistant` by default), and never over a file. It has no tool to change, move or delete a note.
- The user syncs the Vault between devices with Syncthing. When two devices change one note, Syncthing keeps both:
  the note and a copy named `<name>.sync-conflict-YYYYMMDD-HHMMSS-<DEVICEID7>.md`, where `<DEVICEID7>` is the first 7
  characters of the ID of the device that made the other change. The user asked the assistant to merge such copies of
  their journal into the notes and to delete the copies. The assistant could not do it.
- In that Session the model said it would change and delete the notes before it knew it could not. Later it said it had
  deleted files it never touched. The tool descriptions did not say what the tools cannot do.
- The user decided: "I want to be able to collaborate with the agents in my notes."
- The Vault is on this machine. A change to a note does not cross the Custody Boundary. It changes the user's own text,
  which the user may have nowhere else.
- A note can hold text that someone else wrote, with instructions in it. A turn that read a note is tainted (ADR 0020
  amendment).
- Obsidian, Syncthing and the user can change a note at any time, also between the model's read and the change. An
  Approval can be answered hours after it was asked (ADR 0020).
- Obsidian moves a deleted note to `.trash/` at the top of the vault when the user chose "Move to Obsidian trash". It
  keeps the file name and drops the folder. Obsidian does not show `.trash/`; the user restores a note from it with a
  file manager or a plugin.
- `read` returns at most 24 kB of a note (ADR 0037). The model does not see the rest of a longer note.
- ADR 0063 gave the Vault `resolve_conflict` for exactly this merge: the model sends the whole merged note, the Vault
  adds the old text and the copies to the arguments before the Approval, writes the merge over the note and moves the
  copies to `<writable folder>/Sync conflicts/`. It also gave the `conflicts` Lookup, which lists the notes with
  copies and returns a note with all its copies in one result.
- One turn allows 4 tool calls. A call past the limit is told to the model and not run, and the tools stay on offer.

## Decision

The `vault` Connector gets two new Outward Acts, and `write` reaches the whole Vault. Each act offers Once only. No
act offers "for the Session".

- **`edit`** changes one existing note anywhere in the Vault. Its arguments are the path, the version of the note that
  the model read, and a list of changes. A change is an `old` text and a `new` text. Each `old` text must occur exactly
  once in the note. An empty `new` text removes the `old` text. The frontmatter is text like the rest of the note: an
  `edit` may change it, and the diff shows it.
- **`trash`** moves one note to `.trash/` at the top of the Vault. Its arguments are the path and the version the model
  read. In `.trash/` the note keeps its name. When a file with that name is there already, the name gets a number.
- **`write`** creates a new note anywhere in the Vault that `edit` reaches, not only in the writable folder. It never
  writes over a file. Its Approval shows the full text, as before.

Each act asks once, with one exception. An `edit` and a `trash` form a pair when the `edit` merges the text of the
trashed note into the edited one, such as a Syncthing conflict copy into its note. The model asks for the pair in one
call. One Once Approval then covers both: the prompt shows the diff of the edited note and the path of the trashed note.
The backend checks the version of both notes. When either one changed, neither act happens.

`edit` and `trash` replace `resolve_conflict` (ADR 0063). A sync conflict is merged like any other note:

1. `conflicts` without a path lists the notes with copies.
2. `conflicts` with a note's path returns the note and each copy, each ending with its version, as `read` does.
3. One `edit` of the note adds what only the copies hold, with the first copy as its paired `trash`.
4. One `trash` for each further copy, with the version from step 2.

Each call asks Once. A note with one copy costs 2 calls and 1 Approval after the list; each further copy adds a call
and an Approval. The `conflicts` description tells the model this flow, and to tell the user what is left and to say
"continue" when it runs out of calls. The copies go to `.trash/`, not to `Sync conflicts/`.

`read` ends its result with the version of the note: the first 16 hex digits of the SHA-256 of its bytes. A note that
`read` had to cut gets no version, so the assistant cannot change or trash a note over 24 kB.

The backend checks the version twice: when it asks for the Approval, and again right before the change. When the note
changed, it asks nothing or changes nothing, and the model is told to read the note again. When it asks, the Approval
prompt shows the path and a diff of the note before and after the change. The backend computes the diff; it is for
display only. The authority is the arguments, as for every Approval (ADR 0020).

The tool descriptions state the limits first: one note for each call (or one pair), an Approval for each call, no
folders, no hidden folders, no restore from `.trash/`, and no change to a note that was cut on read. A tool result
states what was done and nothing more. The System Framing tells the model to claim only what a tool result shows: to
say that a note was written, changed or trashed only when a tool result in this conversation says so, and to say that the
user will be asked before it proposes a change.

## Why

- Collaboration in the user's notes means to change them. A new note next to the old one leaves the merge to the user.
- Once with a diff shows the user each change before it happens. A change to the user's own text is not a Lookup, and
  an instruction in a note must not be able to change another note without the user.
- One general way to change notes. With `resolve_conflict` next to `edit`, two tools could do the same merge, with
  different checks and different places for the copies; the model could pick the wrong one. A conflict copy is a
  note like any other, so `edit` and `trash` suffice, and the Approval shows a diff instead of the whole merged note.
- The pair halves the prompts of a merge of conflict copies, and the user still sees every change. The trash of a
  copy whose text was just merged is part of the same change. The prompt shows both, so nothing happens that the user
  did not see.
- No "for the Session": after a read the turn is tainted, and one yes would let a note's text change other notes.
- Changes as `old` and `new` texts keep the rest of the note out of the model's hands. The model cannot drop or rewrite
  a paragraph it did not name. The diff is short and easy to read on the phone.
- The frontmatter is plain text in the file. A rule of its own would add code and no protection; the diff shows the
  change.
- `write` creates only new files, so it cannot destroy text anywhere. The user wants new notes where they belong, such
  as a day note in the journal folder.
- The version check stops a change against a note that someone changed after the model read it. The user's newer text
  is not lost, and the diff the user approved is the change that is made.
- Without a version for a cut note, the model never changes a note it did not see in full.
- `.trash/` makes a delete reversible with the tool the user already uses. It is where Obsidian keeps deleted notes.
- Limits stated first, and results that state only what was done, give the model no room to promise or claim a change.
  The Disclosure under the reply shows what really happened.

## Considered options

- **Replace the whole note.** Rejected for now. The model must copy every line it keeps, and a small model drops or
  rewrites lines. The diff shows the loss, but a user who approves on the phone can miss it. It can come back when an
  evaluation shows that models copy long notes without loss.
- **A real delete.** Rejected. The user may have no other copy. Syncthing can also delete the note on every device.
- **`move` and rename.** Deferred. Obsidian rewrites the links to a note that the user renames in Obsidian. The
  assistant would break those links. They come back when the assistant can update the links too.
- **Changes in the writable folder only.** Rejected. The user wants to work in their own notes, such as the journal.
- **Keep `resolve_conflict` (ADR 0063) next to `edit` and `trash`.** Rejected. See Why. It also made the model copy
  the whole note, the risk that "Replace the whole note" names.
- **A pair with any number of trashes, for a note with several copies.** Rejected for now. One trash for each `edit`
  keeps the prompt short; a further copy is one `trash` more. It can come back when notes with many copies are common.
- **"For the Session" for `edit` or `trash`, to merge many notes in a row.** Rejected. Each change is to the user's
  own text, and the turn is tainted after a read. The pair covers the common case.
- **One Approval for any list of acts.** Rejected. A long list on the phone gets approved without being read.
- **`write` only in the writable folder.** Rejected. A new note cannot destroy text, and the user wants notes in their
  own folders.
- **Keep `edit` out of the frontmatter.** Rejected. See Why.
- **Read and change long notes in parts.** Deferred. It needs a read in parts and a version of the whole note. Until
  then a note over 24 kB cannot be changed or trashed.
- **A version the backend keeps from the last read in the Session.** Rejected. The model copies a short version, and the
  Approval is then bound to it with the other arguments. The backend keeps no state for it.
- **A file lock on the note from the check to the rename.** Rejected. Obsidian and Syncthing do not honour it, and the
  window is milliseconds. See Consequences. The backend does hold a lock of its own around the check and the rename,
  so two of its own changes to one note never cross.

## Consequences

- **Where.** `edit`, `trash` and `write` reach every note `read` reaches. They never reach a hidden folder, the
  Notebook folder when it lies inside the Vault, a link that leads out of the Vault, or a file other than `.md`,
  `.markdown` and `.txt`. The domain and the adapter check the path, as for `write` (ADR 0037). The adapter writes only
  the trash move into a hidden folder; it never reads `.trash/`.
- **The writable folder** no longer limits `write`. The tool description names it as the place for the assistant's
  own notes, such as summaries, when the user names no other folder. The settings page still shows it.
- **Bounds.** One note for each call, or one `edit` and one `trash` as a pair. At most 20 changes in one `edit`, a note
  of at most 100 kB after the change. No call takes a folder or a pattern. Merging a note with ten conflict copies is one
  paired call and nine `trash` calls, each with its own Approval.
- **Writing.** The adapter reads the note, checks the version, applies the changes in memory, and writes the result to
  a file next to the note that it then renames over the note. A change by another program between the check and the
  rename is lost. This is an accepted risk: the window is a few milliseconds. Syncthing makes a conflict copy when
  another device changed the note at the same time. The file next to the note is hidden and named
  `.syncthing.<name>.<id>.tmp`, as Syncthing names its own, so Syncthing does not sync it; it gets the note's
  permissions when it is made. The rename makes a new file: the note loses its birth time, its extended attributes, and
  any hard link to it, which keeps the old text.
- **Escaped text.** A `read` reaches the model with `&`, `<` and `>` escaped, as every Connector result does. A change
  whose `old` text occurs once only after `&amp;`, `&lt;` and `&gt;` are undone is applied with both its texts undone.
  `write` undoes them in its content, and Erase Everything compares the undone content. The tool descriptions tell the
  model to send raw characters. A note that holds a literal `&amp;` and that the model writes anew loses it.
- **Line ends.** A change whose `old` text is not in a note with `\r\n` line ends is tried with `\r\n` in both texts,
  so the note keeps its line ends.
- **The diff** shows control characters and invisible format characters, such as `\r`, zero-width spaces and bidi
  overrides, as `\u{..}` escapes, so the user sees every change. An `edit` that changes nothing is refused.
- **Trash.** A pair checks before the change that `.trash/` can take the merged note, so only a change to that note in
  the moments since stops the trash after the note is changed. Where a hard link cannot be made, the move is a rename;
  a note that reaches `.trash/` under the same name between the check and the rename is then replaced. This is an
  accepted risk: it needs another program writing that name in `.trash/` in the same milliseconds.
- **Disclosure.** An `edit` records the path, the version and the changes, so the before and after text of each change.
  A `trash` records the path and the path in `.trash/`. A pair records both in one Disclosure. All are Personal Data.
  The path a note went to is recorded once the act did it; a `write` or `trash` that failed records none.
  Erase of the Disclosure does not undo the change.
- **Erase Everything** (ADR 0041) with the Vault notes still deletes only the notes that `write` created and nobody
  changed, wherever they are in the Vault. It does not undo an `edit` and does not empty `.trash/`. A note the
  assistant wrote and later changed with `edit` counts as changed and stays.
- **Rounds** (ADR 0040) never act. They get none of these tools. They read the tasks in the notes changed since the
  last Round, outside the writable folder, and a note the assistant wrote or changed there counts as the user's.
- **The client** shows a diff in the Approval prompt for `edit`, the path for `trash`, both for a pair, and the full
  text for `write`. The request for an Approval carries the diff next to the arguments.
- **Sync conflicts.** `resolve_conflict` is gone, and with it the `Connector` hook that completed its arguments
  before the Approval. The `conflicts` Lookup stays; its result now carries the versions. It still skips
  `<writable folder>/Sync conflicts/`, so the copies ADR 0063 moved there do not show up again. Nothing writes there
  any more.
- **Wording.** "Trash" in the tools and the client, never "delete", so that the model and the user say what happens.
- We open this decision again when a whole-note replace passes an evaluation, when the assistant should rename notes,
  or when long notes need a change.
