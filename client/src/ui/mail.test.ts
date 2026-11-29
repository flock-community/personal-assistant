import { describe, expect, it } from "vitest";
import { BackendRejected } from "../capture/port";
import { assistFailure, fullDate, folders, initials, labelQuery, listDate, onOpen, paragraphs, parseSender, stepSelection, summaryOf, unchanged, withMail, withoutMail } from "./mail";

describe("parseSender", () => {
  it("splits a name and an address, and drops the quotes around a name", () => {
    expect(parseSender('"Vries, Anna" <anna@example.com>')).toEqual({ name: "Vries, Anna", address: "anna@example.com" });
    expect(parseSender("Anna <anna@example.com>")).toEqual({ name: "Anna", address: "anna@example.com" });
  });
  it("falls back to the address, or to the raw text", () => {
    expect(parseSender("<anna@example.com>")).toEqual({ name: "anna@example.com", address: "anna@example.com" });
    expect(parseSender("anna@example.com")).toEqual({ name: "anna@example.com", address: "anna@example.com" });
    expect(parseSender("Google")).toEqual({ name: "Google", address: "" });
  });
});

describe("initials", () => {
  it("takes the first and the last word", () => {
    expect(initials("Anna de Vries")).toBe("AV");
    expect(initials("anna")).toBe("A");
    expect(initials("")).toBe("?");
  });
});

describe("dates", () => {
  const now = new Date(2026, 10, 11, 15, 0);
  it("lists today by time, this year by day, earlier years with the year", () => {
    expect(listDate(new Date(2026, 10, 11, 9, 5).toUTCString(), now)).toBe("09:05");
    expect(listDate(new Date(2026, 8, 2, 9, 5).toUTCString(), now)).toBe("2 Sep");
    expect(listDate(new Date(2025, 8, 2, 9, 5).toUTCString(), now)).toBe("2 Sep 2025");
  });
  it("shows a header that does not parse as it came", () => {
    expect(listDate("last Tuesday", now)).toBe("last Tuesday");
    expect(fullDate("last Tuesday")).toBe("last Tuesday");
  });
  it("writes the full date for the reading pane", () => {
    expect(fullDate(new Date(2026, 8, 2, 9, 5).toUTCString())).toBe("2 Sep 2026, 09:05");
  });
});

describe("folders", () => {
  it("orders the system labels, drops the rest and sorts the user's labels", () => {
    const labels = [
      { id: "CATEGORY_SOCIAL", name: "CATEGORY_SOCIAL", kind: "system" },
      { id: "SENT", name: "SENT", kind: "system" },
      { id: "Label_2", name: "Zoo", kind: "user" },
      { id: "INBOX", name: "INBOX", kind: "system" },
      { id: "Label_1", name: 'Ho"uses', kind: "user" },
    ];
    expect(folders(labels)).toEqual([
      { query: "in:inbox", name: "Inbox" },
      { query: "in:sent", name: "Sent" },
      { query: 'label:"Houses"', name: 'Ho"uses' },
      { query: 'label:"Zoo"', name: "Zoo" },
    ]);
  });
  it("quotes a label with spaces", () => {
    expect(labelQuery("Tax 2026")).toBe('label:"Tax 2026"');
  });
});

describe("stepSelection", () => {
  it("starts at the ends and stays inside the list", () => {
    expect(stepSelection(-1, 3, 1)).toBe(0);
    expect(stepSelection(-1, 3, -1)).toBe(2);
    expect(stepSelection(2, 3, 1)).toBe(2);
    expect(stepSelection(0, 3, -1)).toBe(0);
    expect(stepSelection(0, 0, 1)).toBe(-1);
  });
});

describe("paragraphs", () => {
  it("splits on blank lines and drops empty ones", () => {
    expect(paragraphs("Hi,\r\n\r\nSee you\nat two.\n\n\n\n-- \nAnna\n")).toEqual(["Hi,", "See you\nat two.", "-- \nAnna"]);
  });
});

describe("onOpen", () => {
  const verdict = { spamOrPhishing: false, assistantInstructions: false, auth: "pass", reason: "" };
  it("asks for what is missing, verdict first, when summarise on open is on", () => {
    expect(onOpen({}, true)).toEqual({ run: ["verdict", "summary"], button: false });
    expect(onOpen({ verdict }, true)).toEqual({ run: ["summary"], button: false });
  });
  it("offers the button instead when it is off, and nothing when all is stored", () => {
    expect(onOpen({ summary: "s" }, false)).toEqual({ run: [], button: true });
    expect(onOpen({ summary: "s", verdict }, false)).toEqual({ run: [], button: false });
  });
});

describe("assistFailure", () => {
  it("offers no retry while Mail assist is switched off under Features: asking again gives the same answer", () => {
    expect(assistFailure(new BackendRejected("mail-assist-off", "Mail assist is switched off under Features")).retry).toBe(false);
  });

  it("words each failure, with no retry for a mail too long for the model", () => {
    expect(assistFailure(new BackendRejected("model-unavailable"))).toEqual({ text: "The model did not answer.", retry: true });
    expect(assistFailure(new BackendRejected("mail-unavailable"))).toEqual({ text: "Gmail did not answer.", retry: true });
    expect(assistFailure(new BackendRejected("mail-too-long"))).toEqual({ text: "This mail is too long for the model.", retry: false });
    expect(assistFailure(new BackendRejected("mail-flagged"))).toEqual({ text: "No act is proposed: the check flagged this mail.", retry: false });
  });
});

describe("unchanged", () => {
  const hit = (id: string) => ({ id, from: "", subject: "", date: "", snippet: "" });
  const shown = [hit("a"), hit("b"), hit("c")];

  it("keeps the shown pages when the fresh first page starts them", () => {
    expect(unchanged(shown, { configured: true, messages: [hit("a"), hit("b")], next: "2", capped: false })).toBe(true);
    expect(unchanged(shown, { configured: true, messages: shown, capped: false })).toBe(true);
  });

  it("replaces them on a new mail, a gone mail or an emptied folder", () => {
    expect(unchanged(shown, { configured: true, messages: [hit("z"), hit("a")], next: "2", capped: false })).toBe(false);
    expect(unchanged(shown, { configured: true, messages: [hit("a"), hit("b")], capped: false })).toBe(false);
    expect(unchanged(shown, { configured: true, messages: [], capped: false })).toBe(false);
  });
});

describe("the inbox list around a button act", () => {
  const hit = (id: string) => ({ id, from: "A <a@example.com>", subject: id, date: "", snippet: "" });

  it("takes the archived mail out and says where it stood, and puts it back there on undo", () => {
    const left = withoutMail([hit("m1"), hit("m2"), hit("m3")], "m2");

    expect(left.messages.map((m) => m.id)).toEqual(["m1", "m3"]);
    expect(left.at).toBe(1);
    expect(withMail(left.messages, hit("m2"), left.at).map((m) => m.id)).toEqual(["m1", "m2", "m3"]);
  });

  it("puts a mail back at the top when its place is not known, never twice, and past the end at the end", () => {
    expect(withoutMail([hit("m1")], "m9")).toEqual({ messages: [hit("m1")], at: -1 });
    expect(withMail([hit("m1")], hit("m9"), -1).map((m) => m.id)).toEqual(["m9", "m1"]);
    expect(withMail([hit("m1")], hit("m1"), 0).map((m) => m.id)).toEqual(["m1"]);
    expect(withMail([hit("m1")], hit("m2"), 7).map((m) => m.id)).toEqual(["m1", "m2"]);
  });

  it("makes a list entry of an open mail, with the start of its body as the snippet", () => {
    const message = { id: "m5", from: "Sam <s@example.com>", to: "", subject: "Hi", date: "Mon", body: "Line one\n\nline   two", truncated: false, inInbox: false, archived: true };

    expect(summaryOf(message)).toEqual({ id: "m5", from: "Sam <s@example.com>", subject: "Hi", date: "Mon", snippet: "Line one line two" });
  });
});
