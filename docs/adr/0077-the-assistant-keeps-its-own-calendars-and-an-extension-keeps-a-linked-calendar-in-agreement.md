# The assistant keeps its own Calendars, and an Extension keeps a Linked Calendar in agreement

Amends ADR 0023, ADR 0046, ADR 0047 and ADR 0049.
Amended by ADR 0095: the model names an Event by its title and time, and each kind of write has a switch.

## Context

- Today the calendar is one secret ICS address, read through a 5 minute cache and never stored (ADR 0023). The
  backend puts the events of the next `calendar.days` days in each turn. The model cannot change the calendar.
- The user wants more than one calendar, and wants the assistant to create and change events, for example to put a
  mail in the calendar.
- The Tasks have a local copy, a contract for one kind of data, and a Sync that keeps the copy in agreement with a
  Connector (ADR 0046, ADR 0047, ADR 0049). The calendar can follow the same pattern.
- A task Extension is connected once, under its id. A user can have several ICS addresses, and later several
  calendars in one Google account.
- Checked in the documentation of Google Calendar v3, Microsoft Graph and CalDAV on 2026-12-07:
  - Each gives an opaque point to read the changes from (a sync token or a delta link). The point can expire, and a
    full read then follows. A removed event is named in the changes.
  - Google and CalDAV cannot limit a read of the changes to a span of time. Graph v1.0 requires one.
  - Google and CalDAV return a series and its exceptions. Graph v1.0 returns only single occurrences. All three name an
    occurrence of a series by the series and its original start.
  - Each can make a create safe to repeat: a client-chosen id (Google), a `transactionId` (Graph), or a PUT with
    `If-None-Match` to a client-chosen name (CalDAV). Google and CalDAV refuse a write with a stale etag.
  - Graph sends mail to the attendees when an event with attendees is created or changed. This cannot be switched
    off.
  - A notice of a change needs a public HTTPS address (Google, Graph) or does not exist (CalDAV).
- Calendar assistants such as Gemini in Google Calendar and Copilot in Outlook read the calendar with a tool call when
  they need it. They do not put the calendar in every turn.

## Decision

The assistant keeps its own Calendars and their Events in the database. A Calendar is a Local Calendar, which
exists only on this machine, or a Linked Calendar, which an Extension keeps in agreement with one calendar at a
Connector. A Local Calendar named "Personal" exists from the start.

An Extension for calendars implements a contract for calendars. One Extension serves several calendars: it lists
them, and the core makes a Linked Calendar for each. Every call of the contract names the calendar, and the core
passes only the ids of the calendars that this Extension listed. The first Extension is for ICS addresses. The user
adds, names and removes its calendars in the Extension's settings, one address for each.

The contract has one list, one read and three writes:

- `calendars` lists the calendars, each with an id, a name, a colour if the Connector has one, and whether it can be
  written.
- `changes` takes a calendar, the point of the last read and a span of time. It returns the occurrences that changed in
  the span, the ids of the removed ones, the next point, and whether it returned everything. It says when the point
  has expired.
- `create`, `change` and `delete` act on one occurrence. Each carries a key, and a repeated write with the same key
  changes nothing. `change` and `delete` carry the version the core last read, and the Extension refuses the write
  when the Connector has a newer one.

The Extension expands a series into single occurrences. Each occurrence names its series and its original start. The
core stores the occurrences from one year back to one year ahead, and nothing else.

A Sync runs on an interval, five minutes at the start, as for the Tasks. Writes to a Linked Calendar follow ADR
0049: the Approval the user gave at connect covers the changes the user makes in the client, and a change the model
makes asks the user.

The model reads and changes the Calendars with tools. The block of coming events in each turn is removed, and
`calendar.days` with it. A Round still reads the next day of the Calendars.

## Why

- One local store serves the tools, the Calendar tab, the Agenda and a Round. A question about last month needs no
  request outside the machine.
- The contract fits the three Connectors that were checked. A Connector that cannot do a part of it says so in its
  answer, as an expired point or a refused write.
- One Extension with several calendars matches how a Connector holds them: a Google account has several calendars
  behind one sign-in.
- The core holds the list of ids it gave each Extension, so an Extension cannot read or change another Extension's
  calendar or a Local Calendar.
- Occurrences in a span give one kind of row and a plain range query. Graph v1.0 returns only occurrences, so the
  core must handle them in any case.
- A tool call reads only what the turn needs. The block cost tokens in every turn, whether the turn was about the
  calendar or not.

## Considered options

- **One Calendar into which every Extension puts its events.** Rejected. The user cannot show, hide, colour or keep a
  whole source away from the model.
- **An Extension that is connected once for each calendar.** Rejected. A Google account would be connected once for
  each of its calendars, with one sign-in each time.
- **Keep the 5 minute cache for an ICS address and store only Local Events.** Rejected. Each tool would read two
  sources, and a search of past events would read the address again.
- **Store a series with its rule and expand it when read.** Rejected for now. Each query would need the expansion,
  and Graph v1.0 does not return the series.
- **A contract with only the reads, until a Connector can be written.** Rejected by the user. The writes are defined
  now and tested against a fake Extension, so the Sync's write path exists before the first Connector that uses it.
- **Keep the block of coming events next to the tools.** Rejected. Calendar assistants read with a tool, and the
  Latest developments of a Round already hold the next day.

## Consequences

- **This amends ADR 0023.** The ICS address is the first calendar Extension. Its read is a fixed Lookup with no
  Approval and no Disclosure, as before. On the first start the address in the settings becomes one calendar of the
  ICS Extension, named "Calendar", and the old setting is removed.
- **This amends ADR 0046.** There is a second contract, for calendars. An Extension serves several calendars. A task
  Extension stays connected once.
- **This amends ADR 0047 and ADR 0049** for calendars: the same Sync, link, merge by field, and the Connector's value
  wins a field both sides changed.
- Event titles, places and notes of a Linked Calendar can be text written by others. A tool result that holds them is
  Connector content, so the changes of that turn ask for their Approvals as one group (ADR 0065, ADR 0070). A write
  to a Local Calendar in a turn without Connector content asks nothing, as for a local Task.
- Each Calendar has a switch for whether the assistant reads it, on at the start. A Calendar that is off is absent
  from the tools and from a Round. Hiding a Calendar in the Calendar tab is a view setting apart from this switch.
- A Local Event has a title, a start and an end or a whole day, a place, notes, and an optional link to the mail or
  Task it came from. It does not repeat.
- An Event of a Linked Calendar can be part of a series. A change or delete acts on that one occurrence. A change to
  the whole series waits for repeating Local Events.
- Attendees are read and shown, never written. A change to an Event with attendees in a Linked Calendar is refused,
  because Graph would send them mail.
- The Events are Personal Data. Erase Everything removes every Event and keeps the Calendars, the Extension settings
  and the switches. The next Sync brings the Linked Events back.
- An Event older than one year or more than one year ahead is not stored. A question about it has no answer.
- No Extension has a notice of a change. A Sync starts on its interval.
- The Calendar tab creates, moves, resizes, changes and deletes Events in a writable Calendar, shows a colour for each
  Calendar and lets the user hide one.
- We open this decision again when repeating Local Events are built, when a Connector needs a change to a whole
  series, or when a Connector cannot expand a series in a span.
