# A Proposal can inform a Vault note with the stored summary of a mail, on the user's Approval of the exact text

Amends ADR 0034, ADR 0041 and ADR 0079. Builds on ADR 0037, ADR 0064, ADR 0065 and ADR 0076.

## Context

- The Mail tab reads Gmail for the user. Until now no mail text was stored outside the mail cache (ADR 0034). The user
  decided on 2026-11-25 that mail text may enter the Vault, and nothing else: no Fact, no Recall, no Notebook page.
- A mail that only informs, such as a project update, has nothing to answer or do. The user wants its content in a note.
- The Vault's `write` and `edit` are Outward Acts. They offer Once only and show the exact text or the diff (ADR 0064).
- A Proposal is applied as a set. Apply makes the Tasks, and Archive asks its own Approval after them (ADR 0076).
- A Vault note is Connector content in a later turn (ADR 0037). A task write in a turn that holds Connector content asks
  an Approval (ADR 0065).
- The summary of a mail is model output about text a stranger wrote (ADR 0038). A mail the verdict flags may be written
  to steer the assistant.
- The user changes a note with Obsidian and Syncthing at any time. The Vault checks the version of a note it changes.

## Decision

A Proposal can be Inform. The model proposes it, as one of the acts of its triage answer, for a mail that tells the
user something to keep and asks no answer and no action. The run builds the rest; the model does not choose the note or
the text.

- **Text.** The text is `### <day> <subject>`, a blank line, and the stored summary of the mail. A mail with no stored
  summary, or a run with no Vault in use, gets Archive in place of Inform.
- **Note.** The run looks for a note by the words of the subject: the first 4 words of 4 or more letters or digits that
  are no stop word (a short English and Dutch list: "from", "this", "voor", "niet", and the reply and forward words "antw", "doorst", "forward"). A note fits when its path
  or text holds each word as a whole word, not as a part of a longer word. The newest note that fits is the target.
  When none does, the run tries with all but the last word, never fewer than 3 words (a subject with fewer words needs
  all of them). With none, the target is a new note in the writable folder, named `<day> <subject>.md`. The day is the
  day the run started, in the user's time zone, so a report built later shows the same note and text. The match is a
  keyword search over the Vault. The match of the related pages (ADR 0072) reads Notebook pages and Facts, and does not
  reach a Vault note.
- **Amends ADR 0079.** ADR 0079 says the Vault is never searched with mail text. Inform searches the Vault with the
  words of the subject of a mail. The words only select a note, and only a note the user can already read; they leave
  the machine nowhere (the Vault search is local), and the user sees and can change the note before anything is written.
- **Change.** The report shows the note and the text in two fields that the user can change. Apply sends them to the
  Vault as a button act: the first request has no choice and answers the exact request, the second carries the user's
  choice. Only Once and Deny are offered, as the Vault tools offer. Nothing is written before Once. For a note that
  exists, the text is added at its end with the Vault's `edit`, which checks the version of the note it read. The call
  carries only the added text and the note's last line as the place to find (the whole note when that line is empty or
  occurs more than once), so the call does not carry the note in most cases. A name that ends in a note extension, such as
  `.txt`, is looked up as it is first, so no `.txt.md` copy is made. For a note that does not exist, the Vault's `write`
  makes it with the text; `&` is sent as `&amp;` because the Vault unescapes `& < >` in what it writes, so the note holds
  exactly the text the Approval showed. The Approval shows the note, the text and a line that says what the call does
  (adds the text to the end of the note, makes the note with the text, removes the text from the note, moves the note
  to `.trash`). The Disclosure keeps only what the Approval showed: the note's name, the added text and the line that says what the call does (`{does, note, text}`), never the note or its last line. For a new note it also keeps the path the note got.
- **Set.** Inform is applied as a set with the Tasks and Archive: the Tasks first, then Inform, then Archive. A denied
  Inform leaves the Tasks and sends no Archive. A mail that is flagged, whose sender check failed, or that has no
  verdict gets no Inform: the backend refuses it, not only the client.
- **Undo all.** The backend records the note and the exact text it wrote. Undo all asks the Vault's Approval again,
  Once. A note Inform made, whose text nobody changed, goes to `.trash/` with `trash`. In any other case the text goes
  out of the note with `edit`, and only that text. When the text cannot be removed, because the user changed it, took
  the note away, the text occurs more than once, or the note is over 24 kB, nothing is changed: the backend drops the
  Inform record, answers `STAYS` with the note, and Undo all goes on with the Tasks and the Archive. The client says
  "The text stays in <note>." A note that is gone needs no act. When no Vault is in use, or the folder cannot be
  read, the backend answers 424 and keeps the record: a read error is not a note that is gone. Whether a note is there is decided by looking for the note (the Vault's `exists`, which follows links inside the Vault as a read does), not by listing its folder: a listing fails for a folder that is not there yet, stops at 200 entries and skips links. A new note in a folder that does not exist yet is made, as `write` makes the folders. After the text stays, the client does not offer the same Inform again for that row until the page is read again; the report then offers it again from the record's note and text, and Apply is refused because the note holds the text, with the words "Untick Inform, or change the note or the text." While no Vault is in use, Undo all undoes the Tasks and the Archive and keeps the Inform record, and says that the text is still in the note: the user presses Undo all again once a Vault is in use, and the text comes out then (decision #44 c). A note that is no longer at its place (moved, or evicted from a cloud folder) is answered like STAYS, with the words "If you moved it, the text is still in it". The backend refuses an Inform whose text the note already holds, so the text is not added twice after STAYS. The note the report proposes is found once for each mail and kept in memory while the row is open; a row with its Inform or closed is not searched for a note again. A row with an Inform record builds its Inform proposal from the record (note and written text), so Undo all brings the form back after a reload. An applied row with an Inform record and no Task stays in the report across later runs until Undo all takes the text out; an archived row or one with a Task leaves as any row does. A row with an Inform record also stays when the user archives its mail in Gmail, so Undo all stays within reach. The backend refuses Inform on a row whose proposals do not include Inform. A name that puts a note where a folder is wanted (`Blocker.md/child`) is refused by the Vault, not taken for a Vault that is off.
- **Two Approvals.** Undo all of an archived mail asks the Approval of the unarchive and the Approval of the Vault. One
  Approval never covers a set (ADR 0020), and the two acts go to two Connectors, so they cannot be one call. The client
  says so next to Undo all.
- **A partial Apply.** When the Tasks were made and Inform was denied or failed, the row says so and keeps the Inform
  part of the form, so the user can try again or pick another note. Undo all still removes the Tasks.
- **Not stored elsewhere.** The text is not a Fact, enters no Recall and no Notebook page. It sits in the Vault note
  and in the row that undoes it (`mail_inbox_run_informs`), which Erase Everything deletes with the report.
- **Erase Everything.** When the user ticks "Also erase the notes the assistant wrote in the Vault", it takes out every
  text Inform added to a note Inform made, also the texts of later Informs, found by the Disclosures (`{does, note,
  text}`). When nothing else is left in the note it deletes the note, as ADR 0041 does for any note the assistant wrote; Undo all moves a note to `.trash`, and Erase Everything also deletes that copy (the `trash` Disclosure keeps its path), so no mail text stays in the Vault except text added to a note that was already there. When the user's own text is also in the
  note it keeps the note and takes out only the Inform texts. Erase takes one line break with the text, so the user's lines on both sides stay apart; Undo all does the same when its text followed a blank line Inform made. Inform removes a text only where it stands on whole lines of the note (it starts a line and ends at a line break or at the end), never from the middle of a line the user wrote, in Erase and in Undo all alike. A text that is no longer in the note once (the user
  changed it) stays, and the note counts as kept. It does not take Inform's text out of a note that was already there:
  the note is the user's, and the record of what Inform added is deleted with the report. The Erase Everything screen
  says so.
- **Later turns.** A note Inform wrote is a Vault note, so it is Connector content like any other (ADR 0037). A task
  write in a turn that read it asks an Approval (ADR 0065). No new rule is needed.
- **Rounds.** A Round reads the notes the user changed (ADR 0040), and so reads the text Inform added. It reaches the
  local model between the same markers as data, with no tools on offer. No code changes for this.

## Why

- The user sees the exact text and the note before anything is written, and can change both. This is the Approval of
  ADR 0064 and the rule of ADR 0076: each act of a set asks for itself.
- The run, not the model, writes the text and picks the note, so the model's answer is only the hint "this mail
  informs". The text is the summary the user can already read, and the user sees it in full.
- A summary of a flagged mail would put text that may steer the assistant into the user's notes. The check is in the
  backend because the client is not a security boundary.
- The Vault tools already check paths, versions and the size of a note, so Inform adds no file access of its own.
- An Undo that removes only the text Inform wrote leaves the changes the user made since.
- A keyword search needs no model call and no index. The user can change the note when it misses.

## Considered options

- **A Vault folder `Mail` with one new note for each mail.** Rejected. The user wants the text in the project note it
  belongs to, and a note per mail only moves the inbox into the Vault.
- **The model writes the text.** Rejected. A second model call on mail text, and text the user has not seen before.
- **The match of the related pages over Vault notes.** Rejected for now. It needs an index of Vault notes. Open this
  decision again when the Vault has one.
- **Always a new note.** Rejected. The user must then merge the notes by hand.
- **Undo moves a changed note to `.trash/`.** Rejected. It would take the user's own text out of the Vault.
- **One Approval for Inform and Archive.** Rejected. Each act asks for itself (ADR 0020, ADR 0076).

## Consequences

- The Vault's `write`, `edit` and `trash` are button acts of the port (`BUTTON_ACTS`). Nothing reaches Gmail besides
  what Archive already does. The egress test lists them.
- The triage answer has a fifth act, `inform`. A stored triage row of an earlier run never holds it.
- Migration V46 (`mail_inbox_run_informs`): one row for each mail, with the note, the text and whether Inform made the
  note.
- A note longer than 24 kB cannot be changed (ADR 0064), so Inform on it is refused. The user picks another note.
- A note that was empty is refused for Inform. When the text Inform wrote is no longer found once, Undo all leaves it
  and says so; the user takes it out by hand.
- Erase Everything keeps the text Inform added to notes that were already there (see the decision above).
- Known limits of Erase Everything: a `.trash` copy that Undo all made keeps its mail text when the user changed the
  copy, and so does a note the model merged away with `edit` and `trash` (its text moved into another note, or the note
  went to `.trash` through a model call). Erase counts only Inform's own button acts, the Vault Disclosures without a
  Session, and a model call never decides what Erase cuts or deletes.
- Two more limits of Erase Everything. The count can be wrong when a note was made, undone and made again: a note that
  is rewritten although nothing was removed counts as erased (fix: `if left == read.text { erased.kept += 1; continue; }`).
  In a note with CRLF line breaks, the text of an anchored Inform is put before the final `\r\n`, giving a mixed
  `A\r\nB\n\nT\n\r\n`; leave it, or treat `\r\n` like `\n`.
- The search for a note runs once for each mail with an open Inform, and its result is kept in memory; a row with an
  Inform record builds its proposal from the record and is not searched. A Vault of many thousand notes can make the
  first report slow; store the target in the row when that happens.
- Open this decision again when the user wants Inform without an Approval, when the Vault has an index the run can
  use for the match, or when the summary is not what the user wants in a note.
