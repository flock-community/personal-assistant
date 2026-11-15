import { describe, expect, it } from "vitest";
import type { RoundStatus } from "../capture/port";
import { briefLabel, lastRoundLabel, runLabel } from "./rounds";
import { formatClock } from "./Transcript";

const round = { outcome: "BRIEFED" as const, endedAt: "2026-11-15T13:05:00Z", notes: 1, tasks: 1, events: 0, mails: 0 };
const status: RoundStatus = {
  enabled: true,
  last: round,
  quiet: false,
  brief: { writtenAt: "2026-11-15T13:05:00Z", text: "The offer is due Friday.", fromMail: false, current: true },
};

describe("rounds", () => {
  it("names the time of the last Round, or that none ran", () => {
    expect(lastRoundLabel(status)).toBe(`Last round ${formatClock("2026-11-15T13:05:00Z")}`);
    expect(lastRoundLabel({ ...status, last: undefined })).toBe("No round yet");
  });

  it("shows the brief, says when an old one is no longer read, and says when there is none", () => {
    expect(briefLabel(status)).toEqual({ text: "The offer is due Friday.", note: `Written ${formatClock("2026-11-15T13:05:00Z")}` });
    expect(briefLabel({ ...status, brief: { ...status.brief!, current: false } }).note).toMatch(/no longer reads it/);
    expect(briefLabel({ ...status, brief: undefined })).toEqual({ text: "No brief yet." });
  });

  it("says what Run now did, or why no Round ran", () => {
    expect(runLabel({ ran: true, round })).toBe("The Round wrote a new brief.");
    expect(runLabel({ ran: true, round: { ...round, outcome: "UNCHANGED" } })).toBe("Nothing changed since the last brief.");
    expect(runLabel({ ran: false, skipped: "no-source" })).toBe("No Round ran: there is nothing to read: no Vault, calendar or mail.");
    expect(runLabel({ ran: false, skipped: "later" })).toBe("No Round ran: later.");
  });
});
