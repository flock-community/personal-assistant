import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { DateTimeField, monthDays, parseTyped, quickPicks, shownTime } from "./DateTimeField";

describe("the date and time field", () => {
  it("takes a time typed with a space or a T, and a date alone at 09:00", () => {
    expect(parseTyped("2026-12-20 19:00")).toBe("2026-12-20T19:00");
    expect(parseTyped(" 2026-12-20T7:05 ")).toBe("2026-12-20T07:05");
    expect(parseTyped("2026-12-20")).toBe("2026-12-20T09:00");
  });

  it("refuses what is not a real day and time", () => {
    expect(parseTyped("2026-02-30 10:00")).toBeUndefined();
    expect(parseTyped("2026-12-20 25:00")).toBeUndefined();
    expect(parseTyped("tomorrow")).toBeUndefined();
  });

  it("shows a time as the app writes it, with the year only when it is not this one", () => {
    const now = new Date(2026, 11, 14, 10, 0);
    expect(shownTime("2026-12-20T19:00", now)).toBe("Sun 20 Dec 19:00");
    expect(shownTime("2027-01-04T09:00", now)).toBe("Mon 4 Jan 2027 09:00");
    expect(shownTime("", now)).toBeUndefined();
  });

  it("offers later today only while 18:00 is ahead, then tomorrow and next Monday at 09:00", () => {
    expect(quickPicks(new Date(2026, 11, 14, 10, 0))).toEqual([
      { label: "Later today", value: "2026-12-14T18:00" },
      { label: "Tomorrow", value: "2026-12-15T09:00" },
      { label: "Next Monday", value: "2026-12-21T09:00" },
    ]);
    expect(quickPicks(new Date(2026, 11, 18, 19, 0)).map((pick) => pick.value)).toEqual([
      "2026-12-19T09:00",
      "2026-12-21T09:00",
    ]);
  });

  it("lays a month out in whole weeks from Monday", () => {
    const days = monthDays(new Date(2026, 11, 1));
    expect(days).toHaveLength(35);
    expect(days[0]?.getDate()).toBe(30);
    expect(days[1]?.getDate()).toBe(1);
    expect(days[34]?.getDate()).toBe(3);
  });

  it("shows the value in the app's format, with its hint and a labelled button", () => {
    const html = renderToStaticMarkup(
      <DateTimeField
        id="at"
        label="First run"
        value="2026-12-20T19:00"
        onChange={() => {}}
        describedBy="at-hint"
        now={() => new Date(2026, 11, 14, 10, 0)}
      />,
    );
    expect(html).toContain('value="Sun 20 Dec 19:00"');
    expect(html).toContain('aria-describedby="at-hint"');
    expect(html).toContain('aria-label="Choose: First run"');
    expect(html).toContain('aria-expanded="false"');
  });
});
