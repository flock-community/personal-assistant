# A change to a Linked Task is sent under the Approval the user gave when connecting

Amends ADR 0020, ADR 0039 and ADR 0040.
Amended by ADR 0077: changes to a Linked Calendar are sent the same way.
Amended by ADR 0080: a Scheduled Task never acts; its scope is a standing Approval for reads only.
Amended by ADR 0093: at a Connector shared with a team, a delete is not carried out and a task that is gone is not
created again.

## Context

- The user wants a change to a Linked Task to reach the Connector.
- A write to a Connector is an Outward Act. It needs an Approval, and the port writes a Disclosure before the call
  (ADR 0020).
- "Nobody answers an Approval in the background" (ADR 0040). An Outward Act the user starts with a button offers
  "always"; one the model proposes does not (ADR 0039).
- A Disclosure today belongs to a Session and a reply. A Sync runs outside both (ADR 0047).
- The user changes a Task in the client. The model changes a Task with a tool. Both end in the same store call,
  which does not know who made the change.
- A Todoist write with a repeated key is not carried out twice (checked on 2026-11-18).
- An earlier draft gave each kind of change its own Approval. The user decided that this adds settings nobody needs:
  a Connector is kept in agreement in full, or not at all.

## Decision

When the user connects a Connector, the client shows what the Extension reads and what it changes, and the user
confirms (ADR 0047). That one answer is the Approval for every change the user makes to a Linked Task: complete,
change, create and delete. Disconnecting revokes it. The Extension's settings hold no Approval for a kind of change.

A change to a Linked Task is stored with its key and with who made it, in the same transaction as the change. The
next Sync sends it.

- A change the user made in the client is sent.
- A change the model made asks the user. The request offers "once", "this Session", "always" and "deny". An "always"
  answer is listed with the other tools the user always allows, not in the Extension's settings.

Each send writes a Disclosure that belongs to no Session.

When both sides changed one Linked Task, the Sync merges by field against the values both sides last agreed on. A
field changed on one side takes that side's value. A field changed on both sides takes the Connector's value, and
the client shows that a local change was replaced. A change on one side and a delete on the other keeps the Task.

## Why

- The user made the change in the client and connected the Connector to keep both sides in agreement. Sending the
  change adds no surprise. This is the reason of ADR 0039, applied to a control in place of a button.
- One answer at the moment of connecting is what the user knows from connecting a tool elsewhere: see what it may
  do, then say yes.
- A model change can come from text the model read (ADR 0048). It needs the user's answer. What the model may always
  do is one list for every tool, so the user finds and revokes it in one place.
- A stored change with a key can be sent again after a failure and cannot create a second task.
- A merge by field keeps both edits when they touch different fields. A timestamp comparison depends on two clocks.

## Considered options

- **An Approval for each kind of change.** Rejected. The user decided against the extra settings.
- **An Approval card for every change.** Rejected. Ticking ten tasks would ask ten times.
- **Model changes are sent under the same Approval.** Rejected. Text in a Connector's task could then change the
  Connector with no answer from the user.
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
- A change to an item that has something to send asks for a Sync at once, so the time in which both sides can change
  one task is seconds, not the interval. The Task service asks, so no caller has to remember it.
- The Rank and a Task in no linked Project are never sent.
- A user who wants to keep one kind of change on this machine cannot. The choice is the projects that are kept.
- Completing a Linked Task that repeats follows ADR 0050.
- Disconnecting removes the changes that were not sent yet. A later connect is a new Approval and sends none of them.
- A change that failed three times is not sent again. The settings page says so, and the item then follows the
  Connector. Each attempt writes a Disclosure.
- A Disclosure of a send holds the id and the key that were sent, not the title.
- Built: complete, reopen, a change of title, description and due day, create and delete, for a change the user
  made in the client. Not built: the request that a change the model made asks the user. Until then a change the
  model makes to a Linked Task is refused, and a Task the model creates in a linked Project stays here.
- A completion is sent before the read of a Sync. A change, a create and a delete are sent after the read and the
  merge, so they cannot overwrite what the Sync has not seen.
- The done mark is not merged: a completion or reopening that waits is not undone by a read.
- The user's own Task is never matched to a task at the Connector by its title. A create is matched by the id the
  Connector returns for its key.
- A delete is not sent when the Connector changed the task, or anything below it, since both sides last agreed. The
  Task then comes back with a note. A change made at the Connector between the read of that Sync and the send is
  not seen and is lost with the delete.
- A Task deleted here stays hidden until the Connector answered. A Linked Task that has a Subtask which exists only
  here cannot be deleted.
- A Task edited here that the Connector deleted is created again at the Connector, with its open Subtasks.
- A new due day keeps the time of day the task has at the Connector, or the change is refused.
- While the Connector is not connected, a change to a Linked Task changes it here and stores nothing to send.
- Each kind of change added raises the version of the connect answer. Until the user confirms the new text, nothing
  is sent.
- Archiving a linked Project here is not sent. It stays refused.
- Open this again when a user loses an edit to the rule for one field changed on both sides.
