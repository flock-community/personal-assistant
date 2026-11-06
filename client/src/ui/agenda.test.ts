import { describe, expect, it } from "vitest";
import { agendaNotice, agendaStart, agendaTitle } from "./agenda";

describe("agenda rows", () => {
  it("shows the date and time of the place the backend sent, and marks an all-day event", () => {
    expect(agendaStart({ title: "Standup", start: "2026-10-26T09:30:00+01:00", allDay: false })).toBe("10-26 09:30  ");
    expect(agendaStart({ title: "Day off", start: "2026-10-29T00:00:00+01:00", allDay: true })).toBe("10-29 all day");
  });

  it("cuts a long title to sixteen characters", () => {
    expect(agendaTitle("Dentist")).toBe("Dentist");
    expect(agendaTitle("Quarterly planning review")).toBe("Quarterly plann…");
  });

  it("says why there are no rows", () => {
    expect(agendaNotice({ configured: false })).toBe("(not configured)");
    expect(agendaNotice(undefined)).toBe("(not read yet)");
    expect(agendaNotice({ configured: true })).toBe("(not read yet)");
    expect(agendaNotice({ configured: true, events: [] })).toBe("(nothing planned)");
    expect(agendaNotice({ configured: true, events: [{ title: "x", start: "2026-10-26T09:30:00+01:00", allDay: false }] })).toBeUndefined();
  });
});
