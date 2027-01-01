import { describe, expect, it } from "vitest";
import type { ReplyStats, ReplyUpdate } from "../capture/port";
import { toLocalMessage } from "./messages";
import { applyReplyUpdate, contextLevel, failedTurn, filledCells, meters, onReconnect, showsDraft, type Draft } from "./streaming";

const stats: ReplyStats = { promptTokens: 4000, completionTokens: 3, window: 16000, tokensPerSecond: 21.6 };
const update = (kind: ReplyUpdate["kind"], text: string, answers = ["u1"]): ReplyUpdate => ({ kind, answers, text, stats });

describe("failedTurn", () => {
  const failed = (failure: ReplyUpdate["failure"], answers = ["u1"]): ReplyUpdate => ({ ...update("failed", "", answers), failure });

  it("keeps the reason the device knows when a reconnect tells of the lost reply again", () => {
    const known = failedTurn(undefined, failed("OUT_OF_MEMORY"));
    expect(failedTurn(known, failed("OTHER"))).toBe(known);
  });

  it("takes the failure of another reply", () => {
    const known = failedTurn(undefined, failed("OUT_OF_MEMORY"));
    expect(failedTurn(known, failed("OTHER", ["u2"]))).toMatchObject({ answers: ["u2"], failure: "OTHER" });
  });

  it("adds what Stop ended to what it ended before", () => {
    const known = failedTurn(undefined, failed("CANCELLED"));
    expect(failedTurn(known, failed("CANCELLED", ["u2"])).answers).toEqual(["u1", "u2"]);
  });
});

describe("applyReplyUpdate", () => {
  it("appends each delta of one reply", () => {
    const draft = [update("delta", "Hel"), update("delta", "lo")].reduce<Draft | undefined>(applyReplyUpdate, undefined);
    expect(draft).toEqual({ answers: ["u1"], text: "Hello", done: false });
  });

  it("replaces the draft with a snapshot, which a reconnect sends mid-reply", () => {
    const draft = [update("delta", "stale"), update("snapshot", "Hello wor"), update("delta", "ld")].reduce<Draft | undefined>(
      applyReplyUpdate,
      undefined,
    );
    expect(draft?.text).toBe("Hello world");
  });

  it("starts over at a delta of another reply", () => {
    const draft = [update("delta", "old"), update("delta", "new", ["u2"])].reduce<Draft | undefined>(applyReplyUpdate, undefined);
    expect(draft).toEqual({ answers: ["u2"], text: "new", done: false });
  });

  it("takes the stored text at done", () => {
    expect(applyReplyUpdate({ answers: ["u1"], text: "Hel", done: false }, update("done", "Hello"))).toEqual({
      answers: ["u1"],
      text: "Hello",
      done: true,
    });
  });

  it("drops the draft of a failed reply, and only that one", () => {
    const draft: Draft = { answers: ["u1"], text: "Hel", done: false };
    expect(applyReplyUpdate(draft, update("failed", ""))).toBeUndefined();
    expect(applyReplyUpdate(draft, update("failed", "", ["u2"]))).toBe(draft);
  });
});

describe("onReconnect", () => {
  it("drops a draft still being written, which a snapshot restores if the reply still is", () => {
    expect(onReconnect({ answers: ["u1"], text: "Hel", done: false })).toBeUndefined();
  });

  it("keeps a stored reply's draft until the stored reply is on screen", () => {
    const done: Draft = { answers: ["u1"], text: "Hello", done: true };
    expect(onReconnect(done)).toBe(done);
  });
});

describe("showsDraft", () => {
  const draft: Draft = { answers: ["u1"], text: "Hello", done: true };
  const user = toLocalMessage({ messageId: "u1", authoredAt: "2026-09-25T09:00:00Z", text: "hi", role: "user" }, "answered");
  const reply = toLocalMessage(
    { messageId: "a1", authoredAt: "2026-09-25T09:00:05Z", text: "Hello", role: "assistant", answers: ["u1"] },
    "answered",
  );

  it("shows the draft until the stored reply to the same messages is on screen", () => {
    expect(showsDraft(draft, [user])).toBe(true);
    expect(showsDraft(draft, [user, reply])).toBe(false);
  });

  it("knows a stored reply that answers no Message by its text", () => {
    const settled: Draft = { answers: [], text: "Changed a.md", done: true };
    const message = { messageId: "a2", authoredAt: "2026-09-25T09:00:05Z", text: "Changed a.md", role: "assistant" as const, answers: [] };
    expect(showsDraft(settled, [user, reply])).toBe(true);
    expect(showsDraft(settled, [toLocalMessage(message, "answered")])).toBe(false);
  });

  it("shows nothing before the first piece", () => {
    expect(showsDraft({ answers: ["u1"], text: "", done: false }, [user])).toBe(false);
    expect(showsDraft(undefined, [user])).toBe(false);
  });
});

describe("meters", () => {
  it("gives the share of the window the prompt takes, and the rounded speed", () => {
    expect(meters(stats)).toEqual({ contextPercent: 25, tokensPerSecond: 22 });
  });

  it("has nothing to show without a window", () => {
    expect(meters({ ...stats, window: 0 })).toBeUndefined();
  });

  it("caps the share at a full window", () => {
    expect(meters({ ...stats, promptTokens: 20000 })?.contextPercent).toBe(100);
  });

  it("fills eight cells and warns at maat's thresholds", () => {
    expect([0, 25, 50, 100].map((v) => filledCells(v))).toEqual([0, 2, 4, 8]);
    expect([49, 50, 79, 80].map(contextLevel)).toEqual(["ok", "filling", "filling", "full"]);
  });

  it("fills a custom cell count", () => {
    expect(filledCells(50, 20)).toBe(10);
    expect(filledCells(100, 20)).toBe(20);
  });
});

describe("approval_needed", () => {
  it("voids the draft: the turn ended without a reply", () => {
    const draft: Draft = { answers: ["u1"], text: "Let me look", done: false };
    expect(applyReplyUpdate(draft, update("approval_needed", ""))).toBeUndefined();
  });
});
