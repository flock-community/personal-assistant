import { describe, expect, it } from "vitest";
import { calendarInput, rangeDay } from "./calendar";

describe("calendar tab", () => {
  it("keeps the place's wall time and drops the offset, and gives an all-day event its dates", () => {
    expect(calendarInput({ title: "Standup", start: "2026-10-26T09:30:00+01:00", end: "2026-10-26T09:45:00+01:00", allDay: false, location: "Zoom" })).toEqual({
      title: "Standup",
      start: "2026-10-26T09:30:00",
      end: "2026-10-26T09:45:00",
      allDay: false,
      extendedProps: { location: "Zoom" },
    });
    expect(calendarInput({ title: "Day off", start: "2026-10-29T00:00:00+01:00", end: "2026-10-30T00:00:00+01:00", allDay: true })).toMatchObject({
      start: "2026-10-29",
      end: "2026-10-30",
      allDay: true,
    });
  });

  it("asks for the UTC date of a range bound", () => {
    expect(rangeDay(new Date("2026-10-26T00:00:00Z"))).toBe("2026-10-26");
  });
});
