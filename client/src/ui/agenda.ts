// Rows match the terminal client's (crates/tui/src/view.rs). `start` is sliced, not parsed, so the browser's zone
// cannot move an event off the place's date and time.

import type { CalendarEvent, CalendarListing } from "../capture/port";

export const AGENDA_ROWS = 6;
const TITLE_CHARS = 15;

export function agendaRows(events: CalendarEvent[], expanded: boolean): CalendarEvent[] {
  return events.slice(0, expanded ? 2 * AGENDA_ROWS : AGENDA_ROWS);
}

export function agendaStart(event: CalendarEvent): string {
  const time = event.allDay ? "all day" : event.start.slice(11, 16);
  return `${event.start.slice(5, 10)} ${time.padEnd(7)}`;
}

export function agendaTitle(title: string): string {
  const chars = [...title];
  return chars.length <= TITLE_CHARS ? title : `${chars.slice(0, TITLE_CHARS - 1).join("")}…`;
}

export function agendaNotice(listing: CalendarListing | undefined): string | undefined {
  if (listing && !listing.configured) return "(not configured)";
  if (!listing?.events) return "(not read yet)";
  if (listing.events.length === 0) return "(nothing planned)";
  return undefined;
}
