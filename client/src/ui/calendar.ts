// The Calendar tab renders in UTC with offsets cut off, so FullCalendar shows the place's wall-clock times whatever
// the browser's zone is, as the agenda does by slicing `start` (ADR 0023).

import type { EventInput } from "@fullcalendar/react";
import type { CalendarEvent } from "../capture/port";

/** The event as FullCalendar reads it: the place's wall time without an offset; all-day events as dates. */
export function calendarInput(event: CalendarEvent): EventInput {
  const cut = event.allDay ? 10 : 19;
  return {
    title: event.title,
    start: event.start.slice(0, cut),
    end: event.end.slice(0, cut),
    allDay: event.allDay,
    extendedProps: { location: event.location },
  };
}

/** The YYYY-MM-DD of a view's range bound; FullCalendar gives it in UTC, which here is the place's date. */
export function rangeDay(bound: Date): string {
  return bound.toISOString().slice(0, 10);
}

/**
 * The browser's wall time as a UTC date, for today and the now line.
 * shortcut: uses the browser's zone, not place.zone; off when the two differ. Upgrade when GET /calendar names the zone.
 */
export function wallNow(now: Date): Date {
  return new Date(now.getTime() - now.getTimezoneOffset() * 60_000);
}
