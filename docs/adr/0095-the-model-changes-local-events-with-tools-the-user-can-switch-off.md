# The model changes Local Events with tools the user can switch off

Amends ADR 0077.

## Context

- ADR 0077 decides that the model changes the Calendars with tools. A write to a Local Calendar asks nothing, unless the
  turn holds Connector content.
- The model reads the Calendars from the calendar block (ADR 0023). The block shows a day, a start and a title. It shows
  no id.
- The block can hold text of a Linked Calendar, which someone else may have written. The block does not mark the turn as
  one that holds Connector content.
- The task tools name a Task by its title, and their Approvals form one group in a turn (ADR 0065, ADR 0070).
- The user wants to choose which changes the assistant may make.

## Decision

The model has the tools `create_event`, `change_event` and `delete_event`. They write to the Local Calendars whose
switch "The assistant reads it" is on, and to no Linked Calendar. An Event is named by its title and by its day or its
start. When Events that differ fit, nothing changes and the model is told the time of each. Equal Events in different Calendars also count as different for this purpose. The calendar block is also
there for a user who has Local Events and no Linked Calendar.

Each tool has a Harness Setting: `calendar.create_events`, `calendar.change_events` and `calendar.delete_events`. They
are on at the start and are shown under Calendar on the Features page. A tool that is off is not offered. A write the
user approved after switching it off is not made.

An Event write asks for an Approval Once when the turn holds Connector content, or when the assistant reads a Linked
Calendar. The request carries `calendar` in the place of the Connector name. It joins the group of the task writes of the
turn and counts toward the same 20 writes.

## Why

- The title and the day are what the block shows and what the user says.
- Text in an invitation cannot change the calendar without the user.
- The same Approval, card and group as for a task write add no new flow.

## Considered options

- **Name an Event by its id, as a listing gives it.** Rejected for now. The calendar block holds no ids. A tool that
  lists Events can add them.
- **A choice of "never", "ask" and "always" for each write.** Rejected. "Always" lets text in an invitation change the
  calendar, and "ask" is what a turn with outside text does.
- **Let auto mode (ADR 0086) cover `create_event`.** Rejected for now. The user switched it on for Projects and Tasks.

## Consequences

- A user with an ICS address whose calendar the assistant reads gets a card for every Event write.
- The model cannot move an Event to another Calendar. The user does that in the Calendar tab.
- When a tool replaces the calendar block, only a turn that read a Linked Event needs to ask. We open this decision
  again then.
