# A Relation is a stored name, and a link is a Fact that joins two Relations

Implements ADR 0007 and its amendment.

## Context

- ADR 0007 gives every Fact a Subject. Until now Extraction wrote every Fact about the user, also a Fact about another
  person. No Relation existed, so nothing could be linked, gathered or erased by person.
- ADR 0007 refuses resolution by the assistant. Two spellings stay two Relations. Only the user links two names, and
  the link is an `asserted` Fact that a Supersede can close.
- The glossary files the user's relation to a person ("Anouk is my sister") as Backstory, about the user. A Fact
  whose Subject is a Relation is not Backstory. An Inference about a Relation is refused by the schema.
- `facts.subject_id` exists since the first migration, without a foreign key. SQLite adds no foreign key to an
  existing column without a rebuild of the table and its full-text index.
- Erase applied to a Relation must leave no reference to it (ADR 0007).

## Decision

A `relations` table holds one row per name, unique ignoring case. Extraction returns, for each statement, `about`
(the name of the person the statement is about, blank for the user) and `sameAs` (the second name of a link). The
backend finds or creates the Relation by name and writes the Fact with that Relation as its Subject, in no durable
part of the user. A link is an `asserted` Fact about the first Relation with `facts.linked_to` set to the second.
Recall adds, after the matched Facts, the current Facts of every Relation a matched Fact is about and of every
Relation that current links join to it. The Notebook writes one page for each group of linked Relations, named after
all their names. Erase Subject destroys the Facts about the Relation, the link Facts that name it and the Relation in
one transaction. Triggers refuse a Fact about an unknown Relation and the erasure of a Relation that a Fact is still
about; `linked_to` has a foreign key.

## Why

- A name is what the user says and what Extraction can copy. Case is not spelling: "alice" and "Alice" are one
  Relation, "Al" and "Alice" are two, as `threads.name` ignores case.
- A link as a Fact keeps one mechanism for history: a wrong link is Superseded, and a superseded link joins nothing.
- The triggers make "no dangling reference" a rule of the store, not only a test, without a rebuild of `facts`.
- One Notebook page per group shows the user what the assistant holds about one person under all names the user
  joined.

## Considered options

- **A separate links table.** Rejected. A link would then have no Statement, no Provenance and no validity interval,
  and could not be Superseded or Corrected like the other Facts.
- **Rebuild `facts` to add a foreign key on `subject_id`.** Rejected. The rebuild must copy the full-text index and
  the embeddings of every Fact for a rule the triggers already keep.
- **Gather only the Facts of the other linked Relations in Recall.** Rejected. A matched Fact about a Relation is a
  sign that the person is in the conversation; their other current Facts are as relevant as the linked ones.

## Consequences

- The Extraction schema has two more required string fields per statement. A model that leaves them blank writes
  Facts about the user, as before.
- Recall can return more Facts than its limit when a Relation has many Facts. The part 4 budget of Context Assembly
  still cuts them.
- Correct rewrites the Statement only. A misheard name stays the name of its Relation until the user renames, links
  or erases it in the client's Relations list (PER-136). A rename to a name another Relation has is refused: only a
  link joins two names.
- Erase Subject is reached from the Relations list, confirmed outside the model (ADR 0013). It has no Session flow.
- We open this decision again when Recall about a Relation needs a budget of its own, or when the assistant may
  propose links.
