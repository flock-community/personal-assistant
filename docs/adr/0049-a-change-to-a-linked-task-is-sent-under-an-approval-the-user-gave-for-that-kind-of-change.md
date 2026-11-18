# A change to a Linked Task is sent under an Approval the user gave for that kind of change

Amends ADR 0020, ADR 0039 and ADR 0040.

## Context

- The user wants a change to a Linked Task to reach the Connector, and wants to choose which kinds of change are
  sent.
- A write to a Connector is an Outward Act. It needs an Approval, and the port writes a Disclosure before the call
  (ADR 0020).
- "Nobody answers an Approval in the background" (ADR 0040). An Outward Act the user starts with a button offers
  "always"; one the model proposes does not (ADR 0039).
- A Disclosure today belongs to a Session and a reply. A Sync runs outside both (ADR 0047).
- The user changes a Task in the client. The model changes a Task with a tool. Both end in the same store call,
  which does not know who made the change.
- A Todoist write with a repeated key is not carried out twice (checked on 2026-11-18).

## Decision

Each kind of change has its own Approval: complete, change the text, change the due day, create and delete. The
user gives or revokes each one on the settings page. None is given at the start.

A change to a Linked Task is stored with its key and with who made it, in the same transaction as the change. The
next Sync sends it.

- A change the user made in the client is sent when its kind has an "always" Approval.
- A change the model made asks the user. The request offers "once", "this Session", "always" and "deny".
- A change whose kind has no Approval stays local. The client shows that it was not sent.

Each send writes a Disclosure that belongs to no Session.

When both sides changed one Linked Task, the Sync merges by field against the values both sides last agreed on. A
field changed on one side takes that side's value. A field changed on both sides takes the Connector's value, and
the client shows that a local change was replaced. A change on one side and a delete on the other keeps the Task.

## Why

- The user made the change in the client, so sending it adds no surprise. This is the reason of ADR 0039, applied to
  a control in place of a button.
- A model change can come from text the model read (ADR 0048). The first one of each kind needs the user's answer.
  The user decided that "always" may follow.
- An Approval for each kind lets the user send completions and keep titles on the machine.
- A stored change with a key can be sent again after a failure and cannot create a second task.
- A merge by field keeps both edits when they touch different fields. A timestamp comparison depends on two clocks.

## Considered options

- **An Approval card for every change.** Rejected. Ticking ten tasks would ask ten times.
- **One Approval for every kind of change.** Rejected. The user could not keep a kind of change local.
- **Model changes are never sent.** Rejected. A task completed in a Session would stay open at the Connector.
- **The later change wins.** Rejected. It needs the clocks of the machine and the Connector to agree.
- **The local value wins a conflict in one field.** Rejected for now. The Connector is where the user's other
  devices write.

## Consequences

- The background send amends ADR 0040: a Sync may act, under an Approval given before. A Round still never acts.
- "Always" for a model change amends ADR 0039 for these acts only.
- A Disclosure no longer needs a Session and a reply. Privacy Status and the Audit Export must show one without.
- The service passes who made the change to the store. A request with no `Origin` header counts as the user today;
  that holds only while the backend listens on loopback.
- The Rank and a Task that is not linked are never sent. Creating a counterpart for a local Task is its own kind of
  change.
- Completing a Linked Task that repeats follows ADR 0050.
- Open this again when a user loses an edit to the rule for one field changed on both sides.
