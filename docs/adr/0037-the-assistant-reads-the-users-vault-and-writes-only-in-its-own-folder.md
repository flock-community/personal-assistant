# The assistant reads the user's Vault and writes only in its own folder

Amended by ADR 0064: the assistant creates, changes and trashes notes anywhere in the Vault, not only in the writable
folder, with an Approval for each change.

Amends ADR 0020, ADR 0021 and ADR 0036.
Amended by ADR 0062: the Vault is chosen and switched on the Features page; off, no Vault is in use and the choice stays.

## Context

- The user keeps their own notes in a folder on this machine, often an Obsidian vault. The notes tell what goes on in
  their life: a journal, projects, plans.
- The user wants the assistant to read these notes for context, to know what the user wrote recently, and to keep
  research and other work it does for them as notes next to their own.
- The notes are on this machine. A read does not cross the Custody Boundary. ADR 0020 asks an Approval and writes a
  Disclosure for a call that leaves the machine.
- A note can hold text that someone else wrote, such as a clipped web page or a pasted mail. It can contain
  instructions.
- The Notebook (ADR 0025, ADR 0028) can be a folder inside the same vault. Context Assembly never reads a Notebook page
  (ADR 0008).
- The user changes Harness Settings on the client's settings page, stored in the database over `config.toml` (ADR
  0036). Those are values the services read on each turn. Addresses and paths, such as the Notebook folder, stay in the
  configuration, because the server has no authentication.

## Decision

The Vault is a folder of the user's own notes. It is set by `vault.path` (or `PA_VAULT_PATH`), by the setup wizard, or
in the client with `PUT /vault`. A choice made in the client is stored in the database and takes the place of the
configured one until the user removes it with `DELETE /vault`. The Vault is off by default.

The model gets the Vault's tools through the OutboundPort, as a Connector named `vault`:

- **Lookups.** `recent`, `list`, `search` and `read`. They read only inside the Vault. They need no Approval and write
  no Disclosure. What they return reaches the model as Connector content, between the markers of ADR 0021.
- **Outward Act.** `write` creates a new Markdown note in the writable folder inside the Vault (`Assistant` by default).
  It offers Once only. It never writes over a file. The Disclosure records the path and the text.

The first current Message of each turn lists the notes that changed last, at most 8, newest first, with the day, the
path and the first words, between `<vault>` markers, after the calendar block. Its cap is `context.vault` (250 tokens).

## Why

- A read of the user's own notes on this machine sends nothing out. An Approval for each read would cost the user a
  prompt for every note and give no protection.
- A note can carry instructions. As Connector content, the turn counts as tainted, so an Outward Act of any Connector
  asks again (ADR 0020 amendment).
- The write changes the user's own files. Once only, with the full text in the prompt, lets the user see each note
  before it exists. A note that already exists is never changed, so a write cannot destroy the user's text.
- The list of recent notes lets the model know what occupies the user without a tool call. Small local models call
  tools unreliably (ADR 0021).
- The Vault is chosen where the user changes the other settings, and stored as they are: in the database, over the
  configuration, until the user removes it. It is not a Harness Setting. A Harness Setting is a value with a range,
  checked without the file system, and `PUT /harness` replaces every stored row at once. The Vault is a folder that
  must exist when it is saved, and the services open it again on each use.
- A path from the client is an exception to ADR 0036, which keeps paths in the configuration. The Vault is read on
  this machine and its text goes only to the model; what a trusted page could already read, the Sessions, it can read
  without the Vault. Hidden folders are never read, and a write needs an Approval for each note.
- Paths are checked twice: the domain refuses absolute paths, `..` and hidden folders before any file is touched, and
  the adapter resolves the path and refuses one that leads out of the Vault, also through a link.

## Considered options

- **An Approval for each read, as for other Lookups.** Rejected. See Why.
- **Read-only access.** Rejected. The user asked for a place where the assistant keeps its work. One folder, Once only,
  and no overwrite keep the write narrow.
- **Notes in Recall through Extraction.** Rejected. The notes are the user's text, not what they told the assistant.
  Facts would duplicate the notes and go stale when the user edits them.
- **`vault.path` and `vault.writable_folder` as Harness Settings.** Rejected. A save of the Harness Settings would have
  to check the file system, and its reset would also turn off a Vault the user chose. See Why.
- **The Vault in the configuration only, as the Notebook folder.** Rejected. The user picks the folder once, in the
  client or the setup, and a restart for it gains nothing: the Vault is read on this machine only.

## Consequences

- **Not read.** Hidden folders (`.obsidian`, `.trash`), files other than `.md`, `.markdown` and `.txt`, links that lead
  out of the Vault or into a hidden folder, and the Notebook folder when it lies inside the Vault. A walk follows no
  link. Limits: 24 kB per read, 20 hits per search or list of recent notes, 200 entries per folder, 20,000 notes per
  walk.
- **Extraction.** Extraction does not read a Lookup's result (ADR 0021 amendment). The Extraction instruction tells the
  model to take nothing from the block of recent notes.
- **Erase.** A read leaves no Disclosure, so its stored result is erased with the Session only.
- **The settings page** shows the Vault in a section of its own: the path, the writable folder, where the choice comes
  from and whether the folder exists. It reads `GET /vault`, and saves with `PUT /vault` and `DELETE /vault`. A blank
  path saved in the client turns the Vault off, also when the configuration names one. Resetting the Harness Settings
  (`DELETE /harness`) leaves the Vault as it is; the Vault's own button forgets it.
- **Context budget.** `context.vault` is a Harness Setting, live like the other budgets.
- **A Vault that disappears.** While its folder does not exist, its tools are not on offer and the block is left out. A
  call to one of its tools is then a Blocked Call (ADR 0031).
