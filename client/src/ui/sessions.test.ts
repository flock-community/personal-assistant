import { describe, expect, it } from "vitest";
import type { SessionSummary } from "../capture/port";
import { SETTLE_AFTER_MS, sessionLabel, sessionList, type Settling } from "./sessions";
import { formatClock } from "./Transcript";

const bike: SessionSummary = { sessionId: "s-2", openedAt: "2026-09-25T09:00:00Z", title: "Choosing a bike", thread: "Bikes", lastActivityAt: "2026-09-25T09:00:00Z" };
const garden: SessionSummary = { sessionId: "s-1", openedAt: "2026-09-24T09:00:00Z", thread: "Garden", lastActivityAt: "2026-09-24T09:00:00Z" };
const closed: SessionSummary = { sessionId: "s-0", openedAt: "2026-09-23T09:00:00Z", closedAt: "2026-09-23T10:00:00Z", title: "Tax return", lastActivityAt: "2026-09-23T10:00:00Z" };

const awake: Settling = { now: Date.parse("2026-09-25T10:00:00Z"), busy: new Set(), choices: {} };
const dayAfterBike: Settling = { ...awake, now: Date.parse(bike.lastActivityAt) + SETTLE_AFTER_MS };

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
    expect(sessionList([bike, garden, closed], "s-1", { ...awake, now: Date.parse(garden.lastActivityAt) })).toEqual([
      { sessionId: "s-2", label: "Choosing a bike", current: false, openedAt: bike.openedAt, settled: false },
      { sessionId: "s-1", label: `Garden ${formatClock(garden.openedAt)}`, current: true, openedAt: undefined, settled: false },
    ]);
  });

  it("puts a current Session the backend does not list yet first, as a new session", () => {
    expect(sessionList([bike], "s-9", awake)).toEqual([
      { sessionId: "s-9", label: "New session", current: true, settled: false, fresh: true },
      { sessionId: "s-2", label: "Choosing a bike", current: false, openedAt: bike.openedAt, settled: false },
    ]);
  });

  it("shows a new session while none is current", () => {
    expect(sessionList([], undefined, awake)).toEqual([{ sessionId: undefined, label: "New session", current: true, settled: false, fresh: true }]);
  });

  const settledIds = (settling: Settling, current?: string) =>
    sessionList([bike, garden], current, settling)
      .filter((item) => item.sessionId)
      .map((item) => `${item.sessionId}${item.settled ? " settled" : ""}`);

  it("settles a Session quiet for a day, below the active ones, and keeps the current one listed", () => {
    expect(settledIds(awake, "s-2")).toEqual(["s-2", "s-1 settled"]);
    expect(settledIds({ ...awake, now: Date.parse(bike.lastActivityAt) + SETTLE_AFTER_MS - 1 }, "s-2")).toEqual(["s-2", "s-1 settled"]);
    expect(settledIds(dayAfterBike, "s-2")).toEqual(["s-2 settled", "s-1 settled"]);
  });

  it("never settles a Session that is replying or waits on an Approval", () => {
    expect(settledIds({ ...dayAfterBike, busy: new Set(["s-1"]) })).toEqual(["s-1", "s-2 settled"]);
  });

  it("holds the user's Settle or Unsettle until the Session's last activity moves on", () => {
    const settledBike = { "s-2": { lastActivityAt: bike.lastActivityAt, settled: true } };
    expect(settledIds({ ...awake, choices: settledBike })).toEqual(["s-2 settled", "s-1 settled"]);
    expect(settledIds({ ...awake, choices: { "s-2": { lastActivityAt: "2026-09-25T08:00:00Z", settled: true } } })).toEqual(["s-2", "s-1 settled"]);
    expect(settledIds({ ...dayAfterBike, choices: { "s-1": { lastActivityAt: garden.lastActivityAt, settled: false } } })).toEqual(["s-1", "s-2 settled"]);
  });
});
