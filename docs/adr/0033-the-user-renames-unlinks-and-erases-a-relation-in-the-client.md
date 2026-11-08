# The user renames, unlinks and erases a Relation in the client

Amends ADR 0007 and ADR 0032.

## Context

- A Relation is the name the user said (ADR 0032). Speech is transcribed by the operating system (ADR 0003), so a
  name can be misheard: "Elis" for "Alice". Extraction then creates a Relation with the wrong name.
- Correct rewrites a Statement only (ADR 0014). A misheard name stays the name of its Relation, and the next Fact about
  "Alice" goes to another Relation.
- ADR 0007 and ADR 0032 say that a wrong link is Superseded. Supersede is for a change in the user's world, and keeps
  the history. A link that was wrong from the start was never true, and a superseded link stays in the Audit Export
  under both names.
- Erase Subject has a service method (ADR 0032). Erase is confirmed in a control that the model cannot trigger, over
  the exact list the user sees (ADR 0013).
- The `relations.name` column is unique ignoring case. Two Relations cannot have one name.

## Decision

The client lists every Relation with its name, the number of Facts about it and the names that current links join to
it. The user can do three things to a Relation, each in the client, outside the model:

- **Rename.** Correct applied to the name. The backend rewrites the name in place and keeps no copy of the old name.
  The Facts and links stay. The Notebook page moves to the new name before the rename returns. A name that another
  Relation has, ignoring case, is refused: the user links the two names, or erases one.
- **Undo a link.** The user erases the link Fact, with the confirmation of ADR 0013 and the erase of Facts. The two
  Relations and their other Facts stay. A wrong link is Erased, not Superseded.
- **Erase.** The client shows every Fact that Erase Subject destroys: the Facts about the Relation and the link Facts
  that name it, superseded ones included. The client sends the ids it showed. The backend erases only when they cover
  every Fact the Relation holds; otherwise it erases nothing and answers that the Relation changed.

## Why

- Rename keeps the Facts. Erase and then saying everything again would lose the Facts the user does not remember to
  say again, and Extraction would write the old Statements again with the misheard name.
- A rename that merges two Relations would move Facts from one person to another. That is resolution, which ADR 0007
  refuses to the assistant. The user already has a verb that joins two names: the link.
- An erased link is gone from Recall, the Notebook and the Audit Export. The user is right to believe that the wrong
  link is gone.
- The ids in the erase request make the confirmation exact. A Fact that Extraction writes about the person after the
  list was shown is not destroyed without the user seeing it.

## Considered options

- **No rename: the user erases and says it again.** Rejected. See Why.
- **Rename into an existing name merges the two Relations.** Rejected. A merge cannot be undone without a record of
  which Facts came from which Relation, and a link gives the same Recall and the same Notebook page.
- **Supersede a wrong link.** Rejected. Supersede means that the world changed. The link stays in history and in the
  Audit Export.
- **A separate unlink endpoint.** Rejected. A link is a Fact (ADR 0032), and the erase of Facts already destroys a Fact
  with everything made from it.
- **Erase Subject without the ids.** Rejected. The confirmation would not be the exact list that is destroyed.

## Consequences

- The Statements of the Facts keep the misheard name. The user Corrects them one by one (ADR 0014). A link Fact keeps
  the Statement the user said.
- A Relation that has the same name in the Session after a rename is the renamed one: the next "Alice" goes to it.
- The user's own Facts that mention the person are not listed in the erase confirmation yet. The threat model asks
  for that list (requirement 11).
- The Session flow of ADR 0013, in which the model proposes what to erase, does not cover Relations yet. The user
  opens the People list in the Erase view.
- We open this decision again when the assistant may propose links, or when a merge of two Relations is needed.
