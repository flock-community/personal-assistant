import type { Calendar, CalendarDraft, CalendarEvent, CalendarInfo, EventDraft, IcsCalendar, IcsCalendarDraft, Problem } from "../src/generated/model/index.ts";
import type { Answer } from "./fake-tasks.ts";

/** Throwaway Calendars for the fake backend (ADR 0077): the Local Calendar Personal and one ICS calendar, Work, kept in
 * memory with a UTC offset like a backend whose place is on UTC. No Sync: an added ICS calendar stays empty. */
export interface CalendarData {
  calendars: CalendarInfo[];
  events: CalendarEvent[];
  ics: IcsCalendar[];
  seq: number;
}

const PERSONAL = "personal";
const WORK = "ics-work";
const COLOURS = ["#7aa2f7", "#c792ea", "#8bd17c", "#ff7a90"];

/** `days` after today at the hour, with the offset of a place on UTC. */
function stamp(now: Date, days: number, hour: number, minute = 0): string {
  return new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + days, hour, minute)).toISOString().replace(/\.\d{3}Z$/, "+00:00");
}

function workEvent(id: string, title: string, start: string, end: string): CalendarEvent {
  return { id, calendarId: WORK, title, start, end, allDay: false, location: undefined, notes: undefined, writable: false, attendees: undefined };
}

/** A few events from today on, in Personal and Work. Work is read only; one of its events has attendees. */
export function calendar(now: Date): Calendar {
  const at = (days: number, hour: number, minute = 0) => stamp(now, days, hour, minute);
  const event = (id: string, calendarId: string, title: string, start: string, end: string, extra: Partial<CalendarEvent> = {}): CalendarEvent => ({
    id,
    calendarId,
    title,
    start,
    end,
    allDay: false,
    location: undefined,
    notes: undefined,
    writable: calendarId !== WORK,
    attendees: undefined,
    ...extra,
  });
  return {
    configured: true,
    events: [
      event("e1", WORK, "Standup", at(0, 9, 30), at(0, 9, 45), { location: "Zoom" }),
      event("e2", PERSONAL, "Dentist", at(1, 14), at(1, 15), { notes: "Bring the insurance card." }),
      event("e3", WORK, "Quarterly planning review with the whole team", at(2, 10), at(2, 11, 30), {
        location: "Room 3",
        attendees: ["Mira de Vries", "Sam Okafor", "Joost Bakker"],
      }),
      event("e4", PERSONAL, "Day off", at(3, 0), at(4, 0), { allDay: true }),
      event("e5", PERSONAL, "Haircut", at(4, 17, 30), at(4, 18)),
      event("e6", PERSONAL, "Lunch with Sam", at(5, 12), at(5, 13), { location: "Cafe" }),
      event("e7", PERSONAL, "Gym", at(6, 7), at(6, 8)),
      event("e8", PERSONAL, "Book club", at(7, 19), at(7, 21)),
    ],
  };
}

export function createCalendarData(now: Date): CalendarData {
  return {
    calendars: [
      { id: PERSONAL, name: "Personal", colour: COLOURS[0], assistantReads: true, extension: undefined, writable: true },
      { id: WORK, name: "Work", colour: COLOURS[1], assistantReads: true, extension: "ics", writable: false },
    ],
    events: [
      ...(calendar(now).events ?? []),
      workEvent("e9", "Sprint retro", stamp(now, -1, 15), stamp(now, -1, 16)),
      { ...workEvent("e10", "Team lunch", stamp(now, 1, 12), stamp(now, 1, 13)), attendees: ["Mira de Vries", "Sam Okafor"] },
    ],
    ics: [{ id: WORK, name: "Work" }],
    seq: 1,
  };
}

const problem = (status: number, code: string, description?: string): Answer => ({ status, body: { code, description } satisfies Problem });

/** A wall time of a draft (YYYY-MM-DDTHH:MM or YYYY-MM-DD) as the backend answers it, on UTC. */
const instant = (wall: string) => (wall.length === 10 ? `${wall}T00:00:00+00:00` : `${wall}:00+00:00`);

function ordered(calendars: CalendarInfo[]): CalendarInfo[] {
  return [...calendars].sort((a, b) => Number(!!a.extension) - Number(!!b.extension) || a.name.localeCompare(b.name));
}

/** The answer to a /calendar, /calendar/events or /calendars route, or undefined for any other. */
export function answerCalendars(data: CalendarData, method: string, url: string, raw: string, now = new Date()): Answer | undefined {
  const body = raw ? (JSON.parse(raw) as Record<string, unknown>) : {};
  const [path, query = ""] = url.split("?");

  if (path === "/calendar" && method === "GET") {
    const params = new URLSearchParams(query);
    const from = params.get("from") ?? now.toISOString().slice(0, 10);
    const to = params.get("to") ?? new Date(now.getTime() + 7 * 86_400_000).toISOString().slice(0, 10);
    if (to <= from) return problem(400, "invalid-fields", "from, to");
    // An event without length still shows on its day.
    const events = data.events
      .filter((event) => event.start < instant(to) && (event.end > instant(from) || event.start >= instant(from)))
      .sort((a, b) => a.start.localeCompare(b.start));
    return { status: 200, body: { configured: true, events } satisfies Calendar };
  }

  const eventRoute = /^\/calendar\/events(?:\/([^/]+))?$/.exec(path!);
  if (eventRoute) {
    const id = eventRoute[1] && decodeURIComponent(eventRoute[1]);
    const existing = data.events.find((event) => event.id === id);
    if (id && !existing) return problem(404, "event-not-found");
    if (existing && !existing.writable) return problem(409, "read-only-calendar");
    if (method === "DELETE" && existing) {
      data.events.splice(data.events.indexOf(existing), 1);
      return { status: 200, body: existing };
    }
    const draft = body as unknown as EventDraft;
    const target = data.calendars.find((calendar) => calendar.id === draft.calendarId);
    if (!target) return problem(404, "calendar-not-found");
    if (!target.writable) return problem(409, "read-only-calendar");
    if (!String(draft.title ?? "").trim()) return problem(400, "invalid-fields", "title");
    if (draft.allDay ? draft.end <= draft.start : draft.end < draft.start) return problem(400, "invalid-fields", "end");
    const values = {
      calendarId: target.id,
      title: draft.title.trim(),
      start: instant(draft.start),
      end: instant(draft.end),
      allDay: draft.allDay,
      location: draft.location || undefined,
      notes: draft.notes || undefined,
    };
    if (method === "PUT" && existing) {
      Object.assign(existing, values);
      return { status: 200, body: existing };
    }
    if (method === "POST" && !id) {
      const event: CalendarEvent = { id: `e-new-${data.seq++}`, ...values, writable: true, attendees: undefined };
      data.events.push(event);
      return { status: 200, body: event };
    }
    return undefined;
  }

  if (path === "/calendars/ics" || path!.startsWith("/calendars/ics/")) {
    const id = path!.split("/")[3];
    if (method === "GET" && !id) return { status: 200, body: data.ics };
    if (method === "POST" && !id) {
      const draft = body as unknown as IcsCalendarDraft;
      if (!String(draft.name ?? "").trim()) return problem(400, "invalid-fields", "name");
      if (!String(draft.address ?? "").startsWith("https://")) return problem(400, "invalid-fields", "address");
      const added: IcsCalendar = { id: `ics-${data.seq++}`, name: draft.name.trim() };
      data.ics.push(added);
      data.calendars.push({ id: added.id, name: added.name, colour: COLOURS[data.calendars.length % COLOURS.length], assistantReads: true, extension: "ics", writable: false });
      return { status: 200, body: added };
    }
    const removed = data.ics.find((each) => each.id === decodeURIComponent(id ?? ""));
    if (method === "DELETE" && removed) {
      data.ics.splice(data.ics.indexOf(removed), 1);
      data.calendars = data.calendars.filter((calendar) => calendar.id !== removed.id);
      data.events = data.events.filter((event) => event.calendarId !== removed.id);
      return { status: 200, body: removed };
    }
    return method === "DELETE" ? problem(404, "calendar-not-found") : undefined;
  }

  const calendarRoute = /^\/calendars(?:\/([^/]+))?$/.exec(path!);
  if (!calendarRoute) return undefined;
  const id = calendarRoute[1] && decodeURIComponent(calendarRoute[1]);
  if (method === "GET" && !id) return { status: 200, body: ordered(data.calendars) };
  const draft = body as unknown as CalendarDraft;
  const invalid = (method === "POST" || method === "PUT") && (!String(draft.name ?? "").trim() ? "name" : draft.colour && !/^#[0-9a-f]{6}$/i.test(draft.colour) ? "colour" : undefined);
  if (invalid) return problem(400, "invalid-fields", invalid);
  if (method === "POST" && !id) {
    const created: CalendarInfo = { id: `c${data.seq++}`, name: draft.name.trim(), colour: draft.colour, assistantReads: draft.assistantReads ?? true, extension: undefined, writable: true };
    data.calendars.push(created);
    return { status: 200, body: created };
  }
  const found = data.calendars.find((calendar) => calendar.id === id);
  if (!found) return problem(404, "calendar-not-found");
  if (method === "PUT") {
    if (found.extension && draft.name.trim() !== found.name) return problem(409, "linked-calendar");
    Object.assign(found, { name: draft.name.trim(), colour: draft.colour ?? found.colour, assistantReads: draft.assistantReads ?? found.assistantReads });
    return { status: 200, body: found };
  }
  if (method === "DELETE") {
    if (found.extension) return problem(409, "linked-calendar");
    if (data.calendars.filter((calendar) => !calendar.extension).length === 1) return problem(409, "last-calendar");
    data.calendars.splice(data.calendars.indexOf(found), 1);
    data.events = data.events.filter((event) => event.calendarId !== found.id);
    return { status: 200, body: found };
  }
  return undefined;
}
