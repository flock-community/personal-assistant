import { describe, expect, it } from "vitest";
import { AGENDA_ROWS, agendaNotice, agendaRows, agendaStart, agendaTitle } from "./agenda";

const base = { id: "e1", calendarId: "personal", writable: true };

describe("agenda rows", () => {
  it("shows the weekday and time of the place the backend sent, and marks an all-day event", () => {
    expect(agendaStart({ ...base, title: "Standup", start: "2026-10-26T09:30:00+01:00", end: "2026-10-26T09:30:00+01:00", allDay: false })).toEqual({ day: "Mon", time: "09:30" });
    expect(agendaStart({ ...base, title: "Day off", start: "2026-10-29T00:00:00+01:00", end: "2026-10-29T00:00:00+01:00", allDay: true })).toEqual({ day: "Thu", time: "all day" });
  });

  it("cuts a long title to fifteen characters", () => {
    expect(agendaTitle("Dentist")).toBe("Dentist");
    expect(agendaTitle("Quarterly planning review")).toBe("Quarterly plan…");
  });

  it("says why there are no rows", () => {
    expect(agendaNotice(undefined)).toBe("(not read yet)");
    expect(agendaNotice({ configured: true })).toBe("(not read yet)");
    expect(agendaNotice({ configured: true, events: [] })).toBe("(nothing planned)");
    expect(agendaNotice({ configured: true, events: [{ ...base, title: "x", start: "2026-10-26T09:30:00+01:00", end: "2026-10-26T09:30:00+01:00", allDay: false }] })).toBeUndefined();
  });

  it("shows twice as many rows when expanded", () => {
    const events = Array.from({ length: 20 }, (_, i) => ({ ...base, title: `e${i}`, start: "2026-10-26T09:30:00+01:00", end: "2026-10-26T09:30:00+01:00", allDay: false }));
    expect(agendaRows(events, false)).toHaveLength(AGENDA_ROWS);
    expect(agendaRows(events, true)).toHaveLength(2 * AGENDA_ROWS);
    expect(agendaRows(events.slice(0, 3), true)).toHaveLength(3);
  });
});
