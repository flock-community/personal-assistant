# The Notebook is a wiki that the model writes from Facts and keeps in an Obsidian vault

Supersedes ADR 0008.

## Context

- ADR 0008 made the Notebook a projection: templates over Facts, computed on read, with no model-written text.
- The user wants to read a wiki: one page of prose per topic, linked pages, an index and a log, in Obsidian, next to
  their own notes. The user also wants to edit those pages, and wants the assistant to keep the edits.
- Recall is the record. The assistant is its sole author: a Fact enters only through Extraction or Consolidation.
- Erase destroys a Fact and everything made from it (ADR 0001). The user confirms an Erase outside the model
  (ADR 0013). Correct keeps no copy of the wrong wording (ADR 0014).
- Thread summaries already show the pattern for text that a model writes from Facts: the summary records the Facts it
  was made from, and Erase writes it again from the Facts that remain (ADR 0001).
- Every model call goes through the `ModelGateway` port (ADR 0002, ADR 0020).
- Obsidian reads a folder of markdown files. It links pages with `[[path|title]]`, reads YAML frontmatter as
  properties, and keeps its settings in `.obsidian`.

## Decision

The Notebook is a wiki that the model writes. Each page is written from a fixed set of Facts, its **Page sources**: a
page about the user for the Facts outside any Thread, a page and a Lexicon page per Thread, and a page per Relation.
Only `asserted` and `confirmed` Facts are sources. A table records each page as last written and its sources. The
backend keeps the pages in the folder that `notebook.path` names, with an index and an append-only log that no model
writes. Context Assembly never reads a page.

An update runs at start, after each Extraction, when a Session closes, and inside Erase. It first reads back every
page that changed since the backend last wrote or read it. A change is a **Page edit**. The backend sends the removed
and added lines to a Session of the day as a Message from the user, between markers that frame them as page text and
not instructions. Extraction turns what the edit states into Facts. The page waits until that Extraction has run.
Then the model writes each page whose sources changed, with the page as it stands as input, so the user's additions
stay. A page with no sources left is deleted.

Erase and Correct release the Fact from the sources of every page that cites it, in the transaction that erases or
corrects it. A released page is written again from its sources alone: the model does not see the old page, which can
still hold the erased or wrong wording. Erase returns after the update. When the model cannot write a released page,
the backend deletes the page.

Each written file carries the frontmatter line `owned-by: personal-assistant`. The backend writes and deletes only
files with that line, and it writes a page only when the file still holds what the backend last wrote or read. When
`notebook.path` is blank, the Notebook is off.

## Why

- A wiki of prose per topic is what the user reads. Templates over Facts give a list, not a page about a topic.
- Facts stay the record, so Recall, Supersede, Correct, Erase and Suppress keep one store and one meaning.
- A Page edit enters Recall as a Message, through Extraction, like anything else the user says. The assistant stays
  the sole author of Recall, and the Audit Export pairs each Statement from an edit with the Message it came from.
- The page sources give Erase an exact list of the pages to write again, as Thread summaries do (ADR 0001).
- The compare-before-write rule means that an edit the user makes while the model writes is read back at the next
  update. It is never written over.
- The marker lets the user keep their own notes and the Obsidian settings in the same vault.

## Considered options

- **Keep ADR 0008 and export the templates to the vault.** Rejected. The user wants pages of prose and wants edits
  kept, and an export overwrites them.
- **Pages as a second store that Context Assembly reads.** Rejected. Recall would have two records that can disagree,
  and an edit would change Recall without Extraction.
- **Apply a Page edit to the page and to Facts directly.** Rejected. A Fact would enter without Extraction, without a
  Message, and without Provenance.
- **Find the pages to write again by searching their text.** Rejected. A page states a Fact in other words, so a text
  search misses it. The sources table does not.
- **A manifest of written files instead of a marker.** Rejected. A lost manifest leaves owned pages in the folder,
  and a page can hold an erased Fact.

## Consequences

- A page is model-written text. The model can state something no source states. The instruction allows only what the
  sources say, and the Audit Export stays the surface that shows every Fact with its Message. Measure this before more
  than one user runs the assistant.
- Erase calls the model for every page that cites the Fact, before it returns. A slow model makes Erase slow.
- A Page edit costs a reply and an Extraction. The reply appears in the Session of the day for Page edits.
- The Message of a Page edit can state an erased Fact again. Erase does not destroy Messages yet (ADR 0001).
- Text the user adds that no Fact states stays on the page until an Erase or a Correct of one of the page's sources.
  Then the page is written from its sources alone, and that text is gone from the page. It stays in the Message.
- A page held by an edit whose reply never came stays held. A later Extraction, or an Erase, releases it.
- An edit to the index is not kept. The log only grows. Its entries name pages, never what a page says.
- A page that the user deletes is written again at the next update. Deleting a page is not an Erase (ADR 0013).
- A page without the `owned-by` line is the user's note. Erase does not reach it. Copies outside the folder are out
  of reach: Obsidian Sync, file recovery snapshots, git and backups. The threat model lists them.
- In a turn whose input holds a Page edit, the vault's text is content the user did not type in the Session. When
  Outward Acts exist, such a turn needs a new Approval for each one, as for Connector content (ADR 0020).
- Pages render no Inference and no Disclosure: neither is a source.
- `GET /notebook` returns the pages as one markdown page with links shown as page names, for the client.
- Suppress is not built. When it is, a suppressed Fact stops being a source, and the pages that cited it are written
  again without it.
- Open this again when the model adds unstated claims to pages, or when more than one user runs the assistant.
