# A Scheduled Task merges safe sync conflicts and asks for every other change

Amends ADR 0064 and ADR 0080.

## Context

- A Scheduled Task makes one model call with no tools and posts a Message. It never acts (ADR 0080). A task such as
  "solve my sync conflicts" can only tell the user about them.
- ADR 0080 deferred a run with tools until a request for an Approval can be stored outside a turn. A request now stays
  open while the user does other things (ADR 0085).
- Syncthing keeps two versions of a note when two devices change it. Most conflicts in a journal are lines that each
  device added.
- ADR 0064 asks Once for each change of a Vault note. Nobody answers an Approval in the background.
- A small local model can drop or rewrite a line of a merge.
- The user wants safe merges to run without a question, per task, and every other change to wait for an answer.

## Decision

A task has a setting for what it may change, kept in its scope: nothing (the default), ask before each change, or ask
and merge safe sync conflicts itself. The built-in tasks have no such setting and change nothing.

**A safe merge.** Before its model call, a run of a task with that setting looks at the notes with sync conflict copies
and merges at most 20 of them. Code merges each copy into its note; the model has no part in it. The result holds every line of the note in
its order, and every line only the copy holds, where the copy has it. Where both added lines in one place, those of the
note come first. The run then moves the copy to `.trash/`. A merge is not safe, and the copy stays, when:

- the frontmatter of the two differs;
- a line only the copy holds looks like a version of a line only the note holds;
- a line only the copy holds is in the note at another place;
- the copy adds the fence of a code block;
- the note or the copy is longer than the read limit;
- the note is empty and the copy is not.

The setting is the standing Approval. Each merge is one `edit` with its paired `trash`, or one `trash` when the copy adds
nothing, with the version checks of ADR 0064. It writes a Disclosure under the id of the task, with the old and the new
text. The Message of the run names each note it merged.

**Asking.** The model of a task that may ask gets the tools of the Vault and of the task list, and at most 12 calls. A
read runs at once. Every change, also one that auto mode covers (ADR 0086), becomes a request for an Approval, and the
model goes on. When the run ends, its requests wait in the Session it opens, each on a card of its own. A change that
waits from an earlier run is not asked again. When the user answers, the change is made or refused, and a Message that no
model writes says which. When the model has nothing to do or to tell, the run posts no Message.

A turn that starts drops the model's work and its requests, as ADR 0080 says. A merge made before that stays, and the
user is told of it.

## Why

- Code can prove that no line is lost. A model cannot, and a text in a note cannot steer code.
- The user sees two versions of one line side by side in the card and chooses. Code cannot know which is right.
- A request stored with its exact arguments needs no turn to go on. The result of the change is known without a model.
- A setting per task limits the standing Approval to the task the user wrote for it.

## Considered options

- **The model writes the merge and code checks that no line is lost.** Rejected. It fails when the model fails, and the
  result is the same when it succeeds.
- **A task that changes notes without asking.** Rejected by the user. A text in a note or a mail could steer it.
- **Ask for safe merges too.** Rejected by the user. It leaves the work to the user.
- **The run as an ordinary turn.** Rejected. Its prompt would be a Message of the user: Extraction would read it, and the
  user would not count as idle.
- **Calls to Connectors outside the Custody Boundary.** Deferred. The scope covers a fixed Gmail query only.

## Consequences

- A line that one device deleted and the other kept comes back.
- Two devices that run the same task can merge one conflict at the same time. The results are equal when both hold the
  same files. Otherwise Syncthing makes a new conflict.
- Each model call of a run has the time limit of a Round, so a run with tools can take longer than one without.
- Erase Everything does not undo a merge and does not empty `.trash/` (ADR 0064).
- A merge that reached `.trash/` is undone by hand, from the Disclosure and the copy in `.trash/`.
