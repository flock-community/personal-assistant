import { describe, expect, it } from "vitest";
import type { SessionSummary } from "../capture/port";
import { sessionLabel, sessionList } from "./sessions";
import { formatClock } from "./Transcript";

const bike: SessionSummary = { sessionId: "s-2", openedAt: "2026-09-25T09:00:00Z", title: "Choosing a bike", thread: "Bikes" };
const garden: SessionSummary = { sessionId: "s-1", openedAt: "2026-09-24T09:00:00Z", thread: "Garden" };
const closed: SessionSummary = { sessionId: "s-0", openedAt: "2026-09-23T09:00:00Z", closedAt: "2026-09-23T10:00:00Z", title: "Tax return" };

describe("sessionLabel", () => {
  it("is the title the assistant gave the Session", () => {
    expect(sessionLabel({ title: "Choosing a bike", thread: "Bikes" }, "2026-09-25T09:00:00Z")).toBe("Choosing a bike");
  });

  it("is the Thread and the time until the Session has a title", () => {
    expect(sessionLabel({ thread: "Garden" }, "2026-09-24T09:00:00Z")).toBe(`Garden ${formatClock("2026-09-24T09:00:00Z")}`);
    expect(sessionLabel({}, "2026-09-24T09:00:00Z")).toBe(`Session ${formatClock("2026-09-24T09:00:00Z")}`);
  });
});

describe("sessionList", () => {
  it("lists the open Sessions in the order the backend gave, and marks the current one", () => {
    expect(sessionList([bike, garden, closed], "s-1")).toEqual([
      { sessionId: "s-2", label: "Choosing a bike", current: false, openedAt: bike.openedAt },
      { sessionId: "s-1", label: `Garden ${formatClock(garden.openedAt)}`, current: true, openedAt: garden.openedAt },
    ]);
  });

  it("puts a current Session the backend does not list yet first, as a new session", () => {
    expect(sessionList([bike], "s-9")).toEqual([
      { sessionId: "s-9", label: "New session", current: true },
      { sessionId: "s-2", label: "Choosing a bike", current: false, openedAt: bike.openedAt },
    ]);
  });

  it("shows a new session while none is current", () => {
    expect(sessionList([], undefined)).toEqual([{ sessionId: undefined, label: "New session", current: true }]);
  });
});
