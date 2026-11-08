# Every fact carries a subject, but the assistant does not resolve who people are

Recall holds facts about people who are not the user, and PER-30 needed "everything about this person" to be answerable — for erasure, for suppression, and for the Audit Export. So every fact carries a **Subject**, defaulting to the user, and a Relation is an addressable entity with a stable identity. But the assistant does **not** decide that "Al", "Alice" and "my sister" are the same person: a Relation is created only where the user names someone plainly, and two spellings stay two subjects.

Taking identity is close to free and cannot be retrofitted — subject identity is unrecoverable from prose after the fact without running an LLM over the whole store and trusting the result, which is the operation ADR-0001 already refused for summaries. Refusing resolution is the trade-off, and it is not free.

## Considered options

Facts as prose with no subject was rejected: per-person erasure degrades to substring search, and the Audit Export can never be organised by person. Identity *with* automatic resolution was rejected as v0 scope, not as a bad idea — it is a ranking-and-merge problem that wants evaluation data the project does not yet have, and getting it wrong silently merges two real people's records, which is worse than leaving them apart.

## Consequences

Duplicate subjects accumulate, and the debt grows with the store: the longer v0 runs, the more there is to merge when resolution does land, and merging is itself an inference over existing data. Recall about a person is incomplete whenever the user's own naming drifts. Both are **throwaway** under PER-9's labelling rule.

## Amendment: the user may link two Relations (PER-8)

What is refused is resolution the assistant performs. When the user asserts that two names are one person ("Al is my sister Alice"), the two Relations are linked. The link is an `asserted` Fact, so a wrong link is Superseded like any other. The assistant never proposes a link: asking "is Al the same person as Alice?" would be an Inference about a Relation, which the glossary does not allow. This leaves the duplicate-subject debt in place but gives the user a way to pay it down.

`Erase Subject` must leave no dangling subject reference. This is where the closest comparables fail — mem0's `delete()` orphans graph nodes, and Graphiti invalidates edges rather than deleting them — so it is a test, not a note.

## Amendment: a wrong link is Erased (ADR 0033)

A link that was wrong from the start is Erased, not Superseded: it was never true, and a superseded link stays in the Audit Export. The user may rename a misheard Relation, but not into the name of another Relation: that would merge two people, which is resolution.
