import { describe, expect, it } from "vitest";
import type { Matter, MatterOption } from "../capture/port";
import { actText, answerText, dueText, eventAt, grouped, lookedText, sourceHref, sweepText, toDecide } from "./matters";

const option = (act: MatterOption["act"], days = 0): MatterOption => ({ label: "Call", consequence: "", act, days });

const matter = (extra: Partial<Matter> = {}): Matter => ({
  id: "1",
  title: "Go?",
  context: "",
  sources: [],
  options: [option("NONE"), option("CREATE_TASK")],
  reason: "",
  state: "OPEN",
  openedAt: "2026-11-16T09:00:00Z",
  ...extra,
});

describe("the decisions", () => {
  it("are grouped by who has to act, and only the user's own count in the menu", () => {
    const matters = [matter(), matter({ id: "2", waitingFor: "The notary" }), matter({ id: "3", state: "SETTLED" })];

    const groups = grouped(matters);

    expect([groups.decide, groups.waiting, groups.closed].map((each) => each.map((m) => m.id))).toEqual([["1"], ["2"], ["3"]]);
    expect(toDecide({ on: true, matters })).toBe(1);
    expect(toDecide(undefined)).toBe(0);
  });

  it("link to a place in the app only", () => {
    const href = (kind: Matter["sources"][0]["kind"], target?: string) => sourceHref({ kind, label: "x", target });

    expect(href("TASK", "7")).toBe("#/tasks/7");
    expect(href("MAIL", "m1")).toBe("#/mail/m1");
    expect(href("EVENT")).toBe("#/calendar");
    expect(href("SOURCE", "#/delegations/1")).toBe("#/delegations/1");
    expect(href("SOURCE", "https://evil.example")).toBeUndefined();
    expect(href("SOURCE", "javascript:alert(1)")).toBeUndefined();
    expect(href("NOTE", "House.md")).toBeUndefined();
  });

  it("say what the program does with each option", () => {
    expect(actText(matter(), option("CREATE_TASK"))).toBe('Adds the task "Call".');
    expect(actText(matter(), option("COMPLETE_TASK"))).toBe("Marks the task as done.");
    expect(actText(matter(), option("POSTPONE_TASK", 7))).toBe("Moves the task's due day to 7 days from today.");
    expect(actText(matter(), option("WRITE_MESSAGE"))).toBe("Keeps it in a task. You send it yourself.");
    const mailed = matter({ sources: [{ kind: "MAIL", label: "Quote", target: "m1" }] });
    expect(actText(mailed, option("WRITE_MESSAGE"))).toBe("Saves it as a draft reply with the mail. You send it yourself.");
    expect(actText(matter(), option("PLAN_EVENT"))).toBe('Puts "Call" in your calendar.');
    expect(actText(matter(), undefined)).toBe("Records your answer.");
    const asked = matter({ sources: [{ kind: "SOURCE", label: "Pi" }] });
    expect(actText(asked, option("NONE"))).toBe("Passes your answer on to Pi.");
  });

  it("plan a whole day, an hour or the times given, and nothing that does not fit", () => {
    expect(eventAt("", "09:00", "")).toBeUndefined();
    expect(eventAt("2026-11-30", "", "")).toEqual({ start: "2026-11-30", end: "2026-12-01", allDay: true });
    expect(eventAt("2026-11-30", "09:30", "")).toEqual({ start: "2026-11-30T09:30", end: "2026-11-30T10:30", allDay: false });
    expect(eventAt("2026-11-30", "23:30", "")?.end).toBe("2026-12-01T00:30");
    expect(eventAt("2026-11-30", "09:00", "11:00")?.end).toBe("2026-11-30T11:00");
    expect(eventAt("2026-11-30", "11:00", "09:00")).toBeUndefined();
    expect(eventAt("2026-11-30", "", "09:00")).toBeUndefined();
  });

  it("say how much a look read, and nothing of that when the model did not answer", () => {
    const sweep = (outcome: string, read: number) => sweepText({ at: "", outcome, read, raised: 0 });

    expect(sweepText({ at: "", outcome: "raised", read: 24, raised: 3 })).toBe("Read 24 things. Found 3 decisions.");
    expect(sweep("nothing", 1)).toBe("Read 1 thing. Found nothing that needs a decision.");
    expect(sweep("failed", 24)).toBe("The model did not answer. It tries again later.");
  });

  it("say after Look now why nothing was read", () => {
    const sweep = { at: "", read: 0, raised: 0 };

    expect(lookedText({ ran: true, sweep: { ...sweep, outcome: "unchanged" } })).toContain("answered or dismissed");
    expect(lookedText({ ran: true, sweep: { ...sweep, outcome: "nothing" } })).toBeUndefined();
    expect(lookedText({ ran: false, skipped: "turn" })).toContain("the assistant is replying");
  });

  it("show what was answered and how late one is", () => {
    expect(answerText(matter({ answerOption: 0, answerText: "before noon" }))).toBe("Call. before noon");
    expect(answerText(matter())).toBeUndefined();
    const now = new Date("2026-11-16T15:00:00");
    expect(dueText("2026-11-14", now)).toEqual({ text: "2 days late", pressing: true });
    expect(dueText("2026-11-16", now)).toEqual({ text: "Due today", pressing: true });
    expect(dueText("2026-11-17", now)).toEqual({ text: "Due tomorrow", pressing: false });
  });
});
