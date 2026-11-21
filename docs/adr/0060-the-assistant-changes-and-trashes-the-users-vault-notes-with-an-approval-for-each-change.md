# The assistant changes and trashes the user's Vault notes, with an Approval for each change

Amends ADR 0037.

## Context

- ADR 0037 lets the assistant read the whole Vault. It writes only new notes, only in its writable folder
  (`Assistant` by default), and never over a file. It has no tool to change, move or delete a note.
- The user syncs the Vault between devices with Syncthing. When two devices change one note, Syncthing keeps both:
  the note and a copy named `<name>.sync-conflict-YYYYMMDD-HHMMSS-XXXX.md`. The user asked the assistant to merge such
  copies of their journal into the notes and to delete the copies. The assistant could not do it.
- In that Session the model said it would change and delete the notes before it knew it could not. Later it said it had
  deleted files it never touched. The tool descriptions did not say what the tools cannot do.
- The user decided: "I want to be able to collaborate with the agents in my notes."
- The Vault is on this machine. A change to a note does not cross the Custody Boundary. It changes the user's own text,
  which the user may have nowhere else.
- A note can hold text that someone else wrote, with instructions in it. A turn that read a note is tainted (ADR 0020
  amendment).
- Obsidian, Syncthing and the user can change a note at any time, also between the model's read and the change. An
  Approval can be answered hours after it was asked (ADR 0020).
- Obsidian moves a deleted note to `.trash/` at the top of the vault when the user chose "Move to Obsidian trash". The
  user can restore it from there.
- `read` returns at most 24 kB of a note (ADR 0037). The model does not see the rest of a longer note.

## Decision

The `vault` Connector gets two Outward Acts. Each one offers Once only.

- **`edit`** changes one existing note anywhere in the Vault. Its arguments are the path, the version of the note that
  the model read, and a list of changes. A change is an `old` text and a `new` text. Each `old` text must occur exactly
  once in the note. An empty `new` text removes the `old` text.
- **`trash`** moves one note to `.trash/` at the top of the Vault. Its arguments are the path and the version the model
  read. In `.trash/` the note keeps its name. When a file with that name is there already, the name gets a number.

`read` ends its result with the version of the note: the first 16 hex digits of the SHA-256 of its bytes. A note that
`read` had to cut gets no version, so the assistant cannot change or trash it.

The backend checks the version twice: when it asks for the Approval, and again right before the change. When the note
changed, it asks nothing or changes nothing, and the model is told to read the note again. When it asks, the Approval
prompt shows the path and a diff of the note before and after the change. The backend computes the diff; it is for
display only. The authority is the arguments, as for every Approval (ADR 0020).

`write` keeps its rules: a new note, only in the writable folder, never over a file.

The tool descriptions state the limits first: one note for each call, an Approval for each call, no folders, no hidden
folders, no restore from `.trash/`, and no change to a note that was cut on read. A tool result states what was done
and nothing more. The System Framing tells the model to say that a note was written, changed or trashed only when a
tool result in the same turn says so, and to say that the user will be asked before it proposes a change.

## Why

- Collaboration in the user's notes means to change them. A new note next to the old one leaves the merge to the user.
- Once with a diff shows the user each change before it happens. A change to the user's own text is not a Lookup, and
  an instruction in a note must not be able to change another note without the user.
- Changes as `old` and `new` texts keep the rest of the note out of the model's hands. The model cannot drop or rewrite
  a paragraph it did not name. The diff is short and easy to read on the phone.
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
- **"For the Session" for `edit`, to merge many notes in a row.** Rejected for now. Each change is to the user's own
  text, and the turn is tainted after a read. See open questions.
- **A version the backend keeps from the last read in the Session.** Rejected. The model copies a short version, and the
  Approval is then bound to it with the other arguments. The backend keeps no state for it.

## Consequences

- **Where.** `edit` and `trash` reach every note `read` reaches. They never reach a hidden folder, the Notebook folder
  when it lies inside the Vault, a link that leads out of the Vault, or a file other than `.md`, `.markdown` and
  `.txt`. The domain and the adapter check the path, as for `write` (ADR 0037). The adapter writes only the trash move
  into a hidden folder; it never reads `.trash/`.
- **Bounds.** One note for each call, at most 20 changes in one `edit`, a note of at most 100 kB after the change. No
  call takes a folder or a pattern. Merging ten conflict copies is ten `edit` calls and ten `trash` calls, each with its
  own Approval.
- **Writing.** The adapter reads the note, checks the version, applies the changes in memory, and writes the result to
  a file next to the note that it then renames over the note. A change by another program between the check and the
  rename is lost. We accept this window of milliseconds. Syncthing makes a conflict copy when another device changed
  the note at the same time.
- **Disclosure.** An `edit` records the path, the version and the changes, so the before and after text of each change.
  A `trash` records the path and the path in `.trash/`. Both are Personal Data. Erase of the Disclosure does not undo
  the change.
- **Erase Everything** (ADR 0041) with the Vault notes still deletes only the notes that `write` created and nobody
  changed. It does not undo an `edit` and does not empty `.trash/`. A note the assistant wrote and later changed with
  `edit` counts as changed and stays.
- **Rounds** (ADR 0040) never act. They get none of these tools.
- **The client** shows a diff in the Approval prompt for `edit` and `trash`. The request for an Approval carries the
  diff next to the arguments.
- **Wording.** "Trash" in the tools and the client, never "delete", so that the model and the user say what happens.
- We open this decision again when the user wants several changes approved at once, when a whole-note replace passes
  an evaluation, or when the assistant should rename notes.

## Open questions

- **Several changes under one Approval.** A merge of many conflict copies asks many times. A "for the Session" choice
  for `trash` only, or one Approval for an `edit` and the `trash` of its conflict copy, would cut the prompts. Both
  weaken the rule that each change to the user's text is seen.
- **Size.** The read limit of 24 kB also limits which notes can be changed. A long note needs a read in parts and a
  version of the whole note.
- **`write` outside the writable folder.** The user may want a new note in their journal folder. This ADR keeps `write`
  in the writable folder.
- **Frontmatter and Obsidian properties.** Whether the backend keeps `edit` out of the frontmatter, or shows it in the
  diff like any other text.
