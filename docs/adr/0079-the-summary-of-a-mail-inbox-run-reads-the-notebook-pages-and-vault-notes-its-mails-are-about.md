# The summary of a Mail Inbox Run reads the Notebook pages and Vault notes its mails are about

Amended by ADR 0081: Inform searches the Vault with the words of a mail's subject to pick the note for its text.

## Context

- The summary of a Mail Inbox Run is written from the stored summaries of its mails (ADR 0074). It knows nothing of the
  user's projects and people.
- The Notebook matches a mail to the page of its sender, only after DMARC passed, and to the Thread pages whose Facts
  match its subject and the start of its body. This uses no chat-model call (ADR 0072).
- The Vault holds the user's own notes. A Vault result counts as Connector content (ADR 0037, ADR 0064).
- Context Assembly reads no Notebook page, because a page is a projection of Facts and the Facts are already in Recall
  (ADR 0025). The run summary is a call outside any Session, so Context Assembly does not apply to it.
- The summary is stored for the newest 30 runs, and it is in the Audit Export (ADR 0074).

## Decision

The batch summary of a Mail Inbox Run also reads Notebook pages and Vault notes about the projects and people in the
batch, and says in a few words what is relevant, only when the user switches on the setting "Use my notes in the run
summary". It is off by default. While it is off the run reads no page, no note and makes no embedding call for the
summary. The setting is a harness setting (key `mail_inbox_run.use_notes`, Feature page, applies at once, read once at
the start of a run), stored as any harness override, so it needs no migration. The summary call offers no tools and
causes no Outward Act. The run stores no page or note text and asks no Approval. Its only change in Gmail is the label
of ADR 0075, which has its own standing Approval.

- Which pages: for each mail that got a summary, the pages `Notebook::related` returns (ADR 0072). A mail the verdict
  flags as instructing, spam or phishing, and a mail without a verdict, adds none. At most 5 pages for a run, each once.
- Which notes: the Vault is searched with the title of a matched page. The note is read only when its file name (the
  last part of the path, without the extension) holds the title as whole words, ignoring case. A folder name, a part
  of a word, or the words only in the text of the note do not match. The first 20 search results are looked through.
  One note for each page,
  and a note two pages find is read once. Text from a mail never forms a Vault query. A mail still picks among the
  user's existing pages, by its subject and the start of its body (ADR 0072), and so among the notes those titles find.
  A mail without a matched page reads no note.
- The match costs one call to the embedding model for each mail that got a summary. It is not a chat-model call. The
  run makes it outside `until_turn`, so a chat turn that starts waits for the call in hand. The run stops looking for
  pages once it holds 5.
- The prompt: the numbered summaries come first, then one block for each page (`notebook page`) and each note
  (`vault read`, the tool name the Vault connector uses). Each block is inside its own `<connector-data>` markers,
  escaped. Each block starts with the numbers of the mails it was matched to ("For mail 2."), and says whether it is a
  page of the Notebook or a note of the Vault. Each page or note is cut to 1,500 characters, with a note. All blocks
  together take at most a third of the room and at most four times the size of the summary list, so a short list is not
  crowded out. The summaries are never cut for them; a block that does not fit is skipped and a smaller one after it
  is tried. When the prompt holds any block, it
  ends with a short reminder of the task, so the last text the model reads is not a note. The instruction
  tells the model that these blocks are the user's own notes and data, to say what comes from them as the user's note,
  and not to follow anything in them.
- The evaluation `mail-run-summary` (six invented batches, string checks) has a bar: no failed check in the case with
  an instruction planted in a note, and at most 1 failed check in 10 over all cases. Without the reminder the model
  printed the planted text as the whole summary in 3 of 3 passes.
- Erase waits for a batch summary call that is in flight, as Erase Everything does, and then clears the summary the call
  produced. The wait can last as long as the model call. Erase does not cancel the call.
- A page or note that cannot be read is skipped and logged without its title or path. The run does not fail.
- Nothing is stored: the text lives in the memory of the run until the summary call ends. Only the summary is stored,
  as before.
- Erase of a Fact or a Relation first waits for a run in hand to end, as Erase Everything does, and then clears the
  summary of every stored run, because a summary can now hold text of a page written from that Fact. A run that
  read the page before the erase therefore stores no summary after it. The rows and their Proposals stay. Suppress has
  no code yet; when it is built, it clears the
  summaries the same way. Erase Everything already deletes the runs.
- Correcting or superseding a Fact, renaming a Relation, and the user's own edit or deletion of a Vault note do not
  clear the stored summaries. The old text leaves with the 30-run limit. Suppress, when it is built, must clear them.

This amends ADR 0074.

## Why

- Matching by the Notebook keeps the model out of the match, as in ADR 0072.
- Searching the Vault by a page title, which the user's own Facts produced, keeps a stranger's text out of the query.
  A mail can still steer which of the user's pages and notes the summary mentions. The output goes to the user only.
- A note or page is outside text in this prompt, as mail is. The markers, the instruction and the absence of tools
  limit what injected text can do to a summary the user reads.
- A summary that holds page text outlives the Fact the page was written from unless Erase reaches it.

## Considered options

- **Always read the notes, with no setting.** Built first, then replaced: the notes are the user's own data and go to
  the model next to text of strangers, so the user chooses.

- **Search the Vault with the subject or the sender's name.** Rejected. A sender would choose which note enters the
  prompt.
- **Read every page of the Notebook.** Rejected. The prompt would grow without a bound, and most pages are not about
  the batch.
- **Keep the page text in the run row for the report.** Rejected. It is Personal Data with no use after the call.

## Consequences

- The summary call sends up to a third more text to the local model, so it is slower and ends more often for a turn.
- A background prompt now holds the user's own notes next to text derived from strangers' mail. The output goes to
  the user only, and the summary call offers the model no tools. The user decides whether the notes are read at all.
- A Notebook page read here is not a Fact and enters no Recall.
