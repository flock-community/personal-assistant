import { describe, expect, it } from "vitest";
import { addDays, calendarInput, contrastOn, eventDraft, rangeDay, wallTime } from "./calendar";

const standup = {
  id: "e1",
  calendarId: "personal",
  title: "Standup",
  start: "2026-10-26T09:30:00+01:00",
  end: "2026-10-26T09:45:00+01:00",
  allDay: false,
  location: "Zoom",
  writable: true,
};

describe("calendar tab", () => {
  it("keeps the place's wall time and drops the offset, and gives an all-day event its dates", () => {
    expect(calendarInput(standup, "#4fd8ff")).toEqual({
      id: "e1",
      title: "Standup",
      start: "2026-10-26T09:30:00",
      end: "2026-10-26T09:45:00",
      allDay: false,
      editable: true,
      color: "#4fd8ff",
      contrastColor: "#000000",
      extendedProps: { event: standup },
    });
    expect(calendarInput({ ...standup, title: "Day off", start: "2026-10-29T00:00:00+01:00", end: "2026-10-30T00:00:00+01:00", allDay: true, writable: false })).toMatchObject({
      start: "2026-10-29",
      end: "2026-10-30",
      allDay: true,
      editable: false,
    });
  });

  it("asks for the UTC date of a range bound", () => {
    expect(rangeDay(new Date("2026-10-26T00:00:00Z"))).toBe("2026-10-26");
  });

  it("sends the wall time FullCalendar shows, in minutes or as a day", () => {
    expect(wallTime(new Date("2026-10-26T09:30:00Z"), false)).toBe("2026-10-26T09:30");
    expect(wallTime(new Date("2026-10-29T00:00:00Z"), true)).toBe("2026-10-29");
    expect(eventDraft(standup)).toMatchObject({ calendarId: "personal", start: "2026-10-26T09:30", end: "2026-10-26T09:45", location: "Zoom" });
    expect(addDays("2026-12-31", 1)).toBe("2027-01-01");
  });

  it("writes black on a light colour and white on a dark one", () => {
    expect(contrastOn("#ffb547")).toBe("#000000");
    expect(contrastOn("#1e1e2e")).toBe("#ffffff");
  });
});
