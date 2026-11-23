import { describe, expect, it } from "vitest";
import { BackendRejected } from "../capture/port";
import { assistFailure, fullDate, folders, initials, labelQuery, listDate, onOpen, paragraphs, parseSender, stepSelection, unchanged } from "./mail";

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
