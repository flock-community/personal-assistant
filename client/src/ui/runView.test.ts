import { afterEach, describe, expect, it, vi } from "vitest";
import type { MailProposal, MailRunRow } from "../capture/port";
import { POLL_MS, finishedKind, finishedText, httpsHost, nextOpenRow, pollWhile, proposalSentence, runCounts, runHeadline, runKey } from "./runView";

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

describe("finishedText", () => {
  it("counts the open mails now, so the line follows a Keep or Skip", () => {
    expect(finishedText(finishedKind(4, { id: 5 }), 3)).toBe("Run finished. 3 open.");
    expect(finishedText(finishedKind(4, { id: 5 }), 2)).toBe("Run finished. 2 open.");
    expect(finishedText(finishedKind(4, { id: 4 }), 2)).toBe("No new mail to take.");
    expect(finishedText("", 2)).toBe("");
  });
});

describe("httpsHost", () => {
  it("is the host of an https link and nothing for any other link", () => {
    expect(httpsHost("https://lists.example.org/u?id=1")).toBe("lists.example.org");
    for (const link of ["javascript:alert(1)", "data:text/html,x", "http://lists.example.org/u", "", undefined, "not a url"]) {
      expect(httpsHost(link), String(link)).toBeUndefined();
    }
  });
});

describe("runHeadline", () => {
  it("says how many mails wait", () => {
    expect(runHeadline(0)).toBe("Nothing waits for you");
    expect(runHeadline(1)).toBe("1 mail waits for you");
    expect(runHeadline(3)).toBe("3 mails wait for you");
  });
});

describe("proposalSentence", () => {
  const p = (act: MailProposal["act"], over: Partial<MailProposal> = {}): MailProposal => ({ act, reason: "", ...over });

  it("names each act and puts the archive last, after a then", () => {
    expect(proposalSentence([p("WAITING_FOR"), p("TASK"), p("ARCHIVE")])).toBe("Add a Waiting for, add a Task, then archive");
    expect(proposalSentence([p("ARCHIVE"), p("REPLY"), p("UNSUBSCRIBE", { link: "https://x.example/u" })])).toBe(
      "Save a reply draft, unsubscribe, then archive",
    );
    expect(proposalSentence([p("INFORM", { note: "Projects/Kerkstraat.md" }), p("ARCHIVE")])).toBe("Add to Projects/Kerkstraat.md, then archive");
  });

  it("is a single word for one act, and empty for none", () => {
    expect(proposalSentence([p("ARCHIVE")])).toBe("Archive");
    expect(proposalSentence([p("KEEP")])).toBe("Keep");
    expect(proposalSentence([])).toBe("");
  });

  it("leaves out an Unsubscribe with no https link, as the card offers none", () => {
    expect(proposalSentence([p("UNSUBSCRIBE"), p("ARCHIVE")])).toBe("Archive");
    expect(proposalSentence([p("UNSUBSCRIBE", { link: "mailto:u@lists.example.org" }), p("ARCHIVE")])).toBe("Archive");
    expect(proposalSentence([p("UNSUBSCRIBE", { link: "http://lists.example.org/u" }), p("ARCHIVE")])).toBe("Archive");
  });

  it("offers Report spam beside the Archive of a flagged mail", () => {
    expect(proposalSentence([p("ARCHIVE")], true)).toBe("Archive or report spam");
    expect(proposalSentence([p("TASK"), p("ARCHIVE")], true)).toBe("Add a Task, then archive");
  });
});

describe("runCounts", () => {
  const mail = (mailId: string, over: Partial<MailRunRow>): MailRunRow => ({ ...row(mailId), runId: 7, ...over });

  it("counts a mail as applied when something was made, also when its archive closed the row", () => {
    const rows = [
      mail("a", { closed: "ARCHIVED", applied: ["TASK"] }),
      mail("b", { closed: "APPLIED", applied: ["REPLY"] }),
      mail("c", { closed: "SPAM" }),
      mail("d", { closed: "ARCHIVED" }),
      mail("e", {}),
      mail("old", { runId: 6 }),
    ];

    expect(runCounts({ id: 7, open: 2, rows })).toEqual({ open: 2, applied: 2, archived: 2, spam: 1, read: 5 });
  });
});

describe("runKey Undo", () => {
  it("is the key of the toast's Undo", () => {
    expect(runKey("u", [row("a")], "a")).toEqual({ act: "undo" });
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
  const rows = [row("a"), row("b", "KEPT"), row("c"), row("d")];
  const open = rows;

  it("moves between the open rows and stays at the ends", () => {
    expect(runKey("j", open, undefined)).toEqual({ focus: "a" });
    expect(runKey("j", open, "a")).toEqual({ focus: "c" });
    expect(runKey("j", open, "d")).toEqual({ focus: "d" });
    expect(runKey("k", open, "c")).toEqual({ focus: "a" });
    expect(runKey("k", open, "a")).toEqual({ focus: "a" });
  });

  it("moves on from a done row to the open row after or before it, not to the first", () => {
    expect(runKey("j", rows, "b")).toEqual({ focus: "c" });
    expect(runKey("k", rows, "b")).toEqual({ focus: "a" });
    const last = [row("a"), row("b"), row("c", "APPLIED")];
    expect(runKey("j", last, "c")).toEqual({ focus: "b" }); // none after: the nearest open row before
    expect(runKey("k", [row("a", "KEPT"), row("b")], "a")).toEqual({ focus: "b" });
  });

  it("maps e, l and s to Archive, Keep and Skip, and ignores any other key", () => {
    expect(runKey("e", open, "a")).toEqual({ act: "archive" });
    expect(runKey("l", open, "a")).toEqual({ act: "keep" });
    expect(runKey("s", open, "a")).toEqual({ act: "skip" });
    expect(runKey("x", open, "a")).toBeUndefined();
    expect(runKey("j", [], undefined)).toBeUndefined();
  });
});
