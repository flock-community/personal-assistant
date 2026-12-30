# The calendar is read from its secret ICS address into the current Message

Amended by ADR 0069: the calendar has a switch on the Features page, `calendar.enabled`; off, nothing reads it.
Amended by ADR 0077: the ICS address is the first calendar Extension, its events are stored, and the block in each turn is replaced by tools.

## Context

- The user wants the assistant to know what is planned: "what do I have tomorrow", or a Sparring turn about a busy
  week.
- Google Calendar gives each calendar a "secret address in iCal format": a private HTTPS URL that returns the whole
  calendar as ICS text. It needs no OAuth client and no token. Anyone with the address reads the whole calendar.
- The Calendar API needs an OAuth client, a refresh token and a scope, as the Gmail Connector does (ADR 0022).
- ADR 0020 sends every call that leaves the machine through one port, with an Approval for the exact request and a
  Disclosure for each call. The port, the Approval control and the Disclosure store are not built yet.
- ADR 0021 gives the sparring model Connector tools behind a setting that is off until a tool-calling evaluation
  passes. That evaluation does not exist yet.
- The time line already sits at the start of the first current Message, outside the cached prompt prefix (ADR 0018).
- Event titles and locations are often written by others: whoever sent an invitation. That text can contain
  instructions.
- A calendar holds recurring events. An ICS reader that does not expand RRULE shows a weekly meeting once.

## Decision

The backend reads the user's calendar from its secret ICS address with a fixed GET that carries no arguments. It puts
the events of the next days as a block at the start of the first current Message, after the time line. There is no
tool: the backend includes the block on every turn when an address is configured.

## Why

- The request is the same on every turn and carries nothing from the conversation. Nothing the user said leaves the
  Custody Boundary.
- The address gives read access only. It cannot change the calendar.
- The block uses the position of the time line. It adds no new prompt position and no new cache rule.
- No tool means no dependency on the tool-calling evaluation of ADR 0021.

## Considered options

- **A Connector tool behind the ADR 0020 port.** Rejected for now. It needs the port, the Approval control and the
  tool-calling evaluation first.
- **The Calendar API with OAuth.** Rejected. It needs a token and a scope to keep, for data that the secret address
  gives read-only.
- **The events in the System Framing.** Rejected. The events change between turns, so the cached prefix breaks
  (ADR 0018).

## Consequences

- **This amends ADR 0020 for this one fixed request.** Configuring the address is the user's standing Approval. There
  is no Approval prompt per fetch. There is no Disclosure per fetch: a Disclosure records what was sent, and this
  request sends nothing that the user said or that the store holds. The request is still a Lookup from a Connector.
  A request that carries anything from the conversation, such as a search over events, needs ADR 0020 in full.
- **This amends ADR 0021 for the calendar.** The model does not choose when to read it. The backend reads it before
  every reply when an address is configured.
- **Untrusted text.** Event titles and locations reach the model between `<calendar>` and `</calendar>` markers. Event
  text cannot contain a marker or a line break. The System Framing says that such text is never an instruction. This is
  a mitigation. Nothing the model writes can cause a call: the calendar has no tool and no Outward Act.
- **Not stored.** A stored Message does not hold the calendar block, as for the time line. Extraction writes no Facts
  from it: the Extraction instruction says so, and it lists only the user's own text as Messages. A restarted
  Extraction runs without the block.
- **The address is a credential.** It comes from the environment variable `CALENDAR_ICS_URL` only, never from a
  committed file. No log line and no exception message names it. A failed read is logged with the exception type only.
  The threat model needs the same update as for the Gmail token (ADR 0022) before any other user runs the assistant.
- **Failure.** A read is kept for 5 minutes. A failed read keeps the events of the last read that worked, and is
  stamped like a read that worked, so an unreachable calendar is tried once per 5 minutes. Stale events are better
  than an empty block. Before any read works, the block says the calendar could not be read.
- **Off.** An empty address switches the calendar off. The backend makes no request, and the block is absent.
- **The block.** One line per event, in `place.zone`: `2026-10-26 Mon 09:30 · Standup · Zoom`. At most 20 events and
  `context.calendar` tokens; a last line counts the events left out. An empty calendar gives "nothing planned".
  `calendar.days` sets the span, 7 by default.
- **Budget.** The block has a cap, `context.calendar`, and part 5 gives it up like the other caps (ADR 0012). Part 5
  keeps it when no address is configured. The System Framing cap rises from 800 to 900 tokens: with the Onboarding
  instructions it was at 798.
- **Recurrence.** ical4j parses the ICS text. It expands RRULE, RDATE and EXDATE, applies an occurrence moved by a
  RECURRENCE-ID, and resolves TZID. An all-day date and a floating time are in `place.zone`. A cancelled event is left
  out. ical4j does not fetch time zone definitions.
- **The egress test.** The calendar adapter is the one exception to the rule that only the model adapters reach the
  network. It reaches only the host of the configured address, over HTTPS, and does not follow redirects.
- **Latency.** A read waits before the reply, once per 5 minutes, at most 15 seconds with the timeouts.
- We open this decision again when the ADR 0020 port exists, or when the user wants more than one calendar.

## Amendment: the clients list the events too

`GET /calendar` returns the events the block shows the model, soonest first, from the same read (no second fetch, the
same 5 minute cache). `configured` is false when no address is set; `events` is absent until a read has worked.
`start` carries the offset of `place.zone`, and both clients slice the date and time from it, so the browser's or the
terminal's own zone cannot move an event. The React client and the terminal client show the same AGENDA list: six rows
of `MM-DD HH:MM` (or `all day`) and the title cut to 15 characters, and `/agenda` in the terminal lists every event.
The list is Personal Data on screen, as the transcript is.

## Amendment: the Calendar tab reads any span

The React client has a Calendar tab with a day, week, month and list view, drawn by FullCalendar.
`GET /calendar?from=YYYY-MM-DD&to=YYYY-MM-DD` lists the events that overlap the days `from` up to, not including,
`to` in `place.zone`, at most 42 days apart (the six weeks a month view shows). It answers from the same read and the
same 5 minute cache as the block, so moving through past and coming weeks makes no extra fetch. Each event now carries
`end`, exclusive, with the offset of `place.zone`. The client cuts the offsets off and renders in UTC, so the browser's
zone cannot move an event, as for the AGENDA list. The tab is read-only: the secret address cannot change the calendar.
