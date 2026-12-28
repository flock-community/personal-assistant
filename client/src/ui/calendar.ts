// The Calendar tab renders in UTC with offsets cut off, so FullCalendar shows the place's wall-clock times whatever
// the browser's zone is, as the agenda does by slicing `start` (ADR 0023). An EventDraft takes the same wall times back
// (ADR 0077).

import type { EventInput } from "@fullcalendar/react";
import type { CalendarEvent, CalendarInfo, EventDraft } from "../capture/port";

/** The colour of a Calendar that has none, and the first one a new Calendar is offered. */
export const CALENDAR_COLOURS = ["#4fd8ff", "#ffb547", "#8bd17c", "#c792ea", "#ff7a90", "#7aa2f7"];

export function calendarColour(calendar: CalendarInfo | undefined): string {
  return calendar?.colour ?? CALENDAR_COLOURS[0]!;
}

/** Black or white, whichever reads on the colour (#rrggbb). */
export function contrastOn(colour: string): string {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(colour.slice(at, at + 2), 16) / 255);
  return 0.2126 * r! + 0.7152 * g! + 0.0722 * b! > 0.5 ? "#000000" : "#ffffff";
}

/** The event as FullCalendar reads it: the place's wall time without an offset; all-day events as dates. Only a
 * writable Event can be dragged. */
export function calendarInput(event: CalendarEvent, colour?: string): EventInput {
  const cut = event.allDay ? 10 : 19;
  return {
    id: event.id,
    title: event.title,
    start: event.start.slice(0, cut),
    end: event.end.slice(0, cut),
    allDay: event.allDay,
    editable: event.writable,
    ...(colour && { color: colour, contrastColor: contrastOn(colour) }),
    extendedProps: { event },
  };
}

/** A wall time FullCalendar gives in UTC, as an EventDraft takes it: YYYY-MM-DDTHH:MM, or YYYY-MM-DD all day. */
export function wallTime(date: Date, allDay: boolean): string {
  return date.toISOString().slice(0, allDay ? 10 : 16);
}

/** The Event's values as a draft, to edit. */
export function eventDraft(event: CalendarEvent): EventDraft {
  const cut = event.allDay ? 10 : 16;
  return {
    calendarId: event.calendarId,
    title: event.title,
    start: event.start.slice(0, cut),
    end: event.end.slice(0, cut),
    allDay: event.allDay,
    location: event.location,
    notes: event.notes,
  };
}

/** The day `days` after YYYY-MM-DD. */
export function addDays(day: string, days: number): string {
  const date = new Date(`${day}T00:00:00Z`);
  date.setUTCDate(date.getUTCDate() + days);
  return date.toISOString().slice(0, 10);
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

const HIDDEN_KEY = "calendar.hidden";

/** The Calendars the user hid in the tab: a view setting of this browser, apart from what the assistant reads. */
export function hiddenCalendars(): Set<string> {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem(HIDDEN_KEY) ?? "[]");
    return new Set(Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : []);
  } catch {
    return new Set();
  }
}

export function saveHiddenCalendars(hidden: Set<string>): void {
  try {
    localStorage.setItem(HIDDEN_KEY, JSON.stringify([...hidden]));
  } catch {
    // Storage off: the choice lasts until the page reloads.
  }
}

const INVALID: Record<string, string> = {
  name: "Give it a name.",
  colour: "Pick a colour.",
  title: "Give it a title.",
  start: "Give a start the calendar can read.",
  end: "Give an end after the start.",
  address: "Give the secret address, starting with https://.",
};

/** What the user reads for a refused Calendar or Event change. */
export function calendarProblem(code: string, description?: string): string {
  switch (code) {
    case "invalid-fields":
      return INVALID[description ?? ""] ?? description ?? "Check the fields and try again.";
    case "linked-calendar":
      return "That calendar is kept by its Extension: remove it in the Calendar Feature's settings.";
    case "last-calendar":
      return "The last local calendar stays.";
    case "read-only-calendar":
      return "That calendar cannot be changed here.";
    default:
      return description ?? code;
  }
}
