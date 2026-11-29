# An Outward Act the user starts with a button offers "always"

Amended by ADR 0049: a change the model makes to a Linked Task offers "always".
Amended by ADR 0066: the first button acts, archive and its undo, offer "once", "always" and "deny", never "this
Session", and "once" and "deny" only for a flagged or unchecked mail; a button's "always" never covers the model.

Amends ADR 0020 and ADR 0022.

## Context

- An Outward Act changes something outside the machine, such as a Gmail label (ADR 0020, ADR 0022).
- Today an Approval for an Outward Act offers "once", "this Session" and "deny". It never offers "always".
- The model proposes an Outward Act in a turn. The user can also start one with a button in the client.

## Decision

An Outward Act the user starts with a button offers "once", "this Session", "always" and "deny". An Outward Act the
model proposes keeps "once", "this Session" and "deny".

## Why

- The user chose the act by pressing the button. A standing grant for the same act adds no surprise.
- A model proposal can come from text the model read. It needs a fresh answer each time or each Session.

## Consequences

- The first button that starts an Outward Act is a later change. This decision adds no code.
- The Gmail Connector keeps its Outward Act list as it is.
