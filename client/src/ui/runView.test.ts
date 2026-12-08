import { afterEach, describe, expect, it, vi } from "vitest";
import type { MailRunRow } from "../capture/port";
import { POLL_MS, finishedLine, nextOpenRow, pollWhile, runKey } from "./runView";

const row = (mailId: string, closed?: MailRunRow["closed"]): MailRunRow => ({
  mailId,
  runId: 1,
  from: "",
  subject: "",
  date: "",
  found: true,
  state: "PROPOSED",
  proposals: [],
  applied: [],
  spam: false,
  closed,
});

afterEach(() => vi.useRealTimers());

describe("pollWhile", () => {
  it("reads again every interval while a run goes, and stops when it ended", async () => {
    vi.useFakeTimers();
    const read = vi.fn().mockResolvedValueOnce(true).mockResolvedValueOnce(true).mockResolvedValueOnce(false);

    pollWhile(read);
    for (let i = 0; i < 5; i++) await vi.advanceTimersByTimeAsync(POLL_MS);

    expect(read).toHaveBeenCalledTimes(3);
  });

  it("schedules the next read after a failed one", async () => {
    vi.useFakeTimers();
    const read = vi.fn().mockRejectedValueOnce(new Error("down")).mockResolvedValueOnce(false);

    pollWhile(read);
    await vi.advanceTimersByTimeAsync(POLL_MS);
    await vi.advanceTimersByTimeAsync(POLL_MS);

    expect(read).toHaveBeenCalledTimes(2);
  });

  it("reads nothing after it was stopped", async () => {
    vi.useFakeTimers();
    const read = vi.fn().mockResolvedValue(true);

    pollWhile(read)();
    await vi.advanceTimersByTimeAsync(POLL_MS * 3);

    expect(read).not.toHaveBeenCalled();
  });

  it("polls every 3 seconds", () => {
    expect(POLL_MS).toBe(3000);
  });
});

describe("finishedLine", () => {
  it("says nothing new was taken when the report is the one before, and counts the open mails after a quick run", () => {
    expect(finishedLine(4, { id: 4, open: 2 })).toBe("No new mail to take.");
    expect(finishedLine(undefined, { id: 0, open: 0 })).not.toBe("No new mail to take.");
    expect(finishedLine(4, { id: 5, open: 3 })).toBe("Run finished. 3 open.");
  });
});

describe("nextOpenRow", () => {
  const rows = [row("a"), row("b", "KEPT"), row("c"), row("d")];

  it("is the next open row, skipping closed ones", () => {
    expect(nextOpenRow(rows, "a")).toBe("c");
  });

  it("falls back to the open row before the last one, and to nothing when none is open", () => {
    expect(nextOpenRow(rows, "d")).toBe("c");
    expect(nextOpenRow([row("a"), row("b", "SKIPPED")], "a")).toBeUndefined();
  });
});

describe("runKey", () => {
  const open = ["a", "c", "d"];

  it("moves between the open rows and stays at the ends", () => {
    expect(runKey("j", open, undefined)).toEqual({ focus: "a" });
    expect(runKey("j", open, "a")).toEqual({ focus: "c" });
    expect(runKey("j", open, "d")).toEqual({ focus: "d" });
    expect(runKey("k", open, "c")).toEqual({ focus: "a" });
    expect(runKey("k", open, "a")).toEqual({ focus: "a" });
  });

  it("maps e, l and s to Archive, Keep and Skip, and ignores any other key", () => {
    expect(runKey("e", open, "a")).toEqual({ act: "archive" });
    expect(runKey("l", open, "a")).toEqual({ act: "keep" });
    expect(runKey("s", open, "a")).toEqual({ act: "skip" });
    expect(runKey("x", open, "a")).toBeUndefined();
    expect(runKey("j", [], undefined)).toBeUndefined();
  });
});
