import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Chore } from "../capture/port";
import { ChoreCard } from "./ChoreCard";
import { choreStatus, unsettled } from "./chores";

const chore: Chore = {
  id: "c1",
  sessionId: "s1",
  replyId: "r1",
  question: "Which worktop?",
  state: "WORKING",
  searches: ["kitchen", "worktop"],
  read: 7,
  toRead: 18,
  now: 'Reading "Quote"',
};
const ended: Chore = { ...chore, state: "FINISHED", read: 18, now: undefined, endedAt: "2026-12-01T09:00:00Z" };

describe("choreStatus", () => {
  it("says how far it is and what it does, or why it waits", () => {
    expect(choreStatus(chore)).toBe('Read 7 of 18. Now: Reading "Quote".');
    expect(choreStatus({ ...chore, waiting: "Waiting for a reply to finish" })).toBe("Read 7 of 18. Waiting for a reply to finish.");
    expect(choreStatus({ ...chore, state: "WAITING", read: 0, toRead: 0, now: "Choosing searches" })).toBe("Now: Choosing searches.");
    expect(choreStatus(ended)).toBe("Finished. Read 18 of 18.");
    expect(choreStatus({ ...ended, state: "LIMIT", read: 9 })).toBe("Stopped reading after 30 minutes of work. Read 9 of 18.");
  });
});

describe("unsettled", () => {
  it("holds until the answer of the ended Chore is on screen", () => {
    expect(unsettled([chore], new Set())).toBe(true);
    expect(unsettled([ended], new Set())).toBe(true);
    expect(unsettled([ended], new Set(["r1"]))).toBe(false);
  });
});

describe("ChoreCard", () => {
  it("offers Stop only while it goes on", () => {
    const render = (each: Chore) => renderToStaticMarkup(<ChoreCard chore={each} onStop={async () => undefined} />);
    expect(render(chore)).toContain("Stop</button>");
    expect(render(chore)).toContain("Searches: kitchen, worktop");
    expect(render(ended)).not.toContain("Stop</button>");
  });
});
