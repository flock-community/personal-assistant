import { describe, expect, it } from "vitest";
import { BackendRejected, type MailVerdict } from "../capture/port";
import { DRAFT_REPLIES, INBOX_RUN, PLAIN_FOLDERS, assistFailure, draftsFullText, fullDate, folders, initials, labelQuery, listDate, onOpen, paragraphs, parseSender, senderCheck, stepSelection, storedFailures, summaryOf, unchanged, withMail, withoutMail } from "./mail";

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
  it("are the folders every mail server has for an account without labels", () => {
    expect(PLAIN_FOLDERS.map((folder) => folder.name)).toEqual(["Inbox", "Sent", "Unread", "Archive", "Spam", DRAFT_REPLIES.name]);
    expect(PLAIN_FOLDERS.map((folder) => folder.query).slice(0, -1)).toEqual(["in:inbox", "in:sent", "is:unread in:inbox", "in:archive", "in:spam"]);
  });
  it("orders the system labels, drops the rest, lists Draft replies and sorts the user's labels", () => {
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
      INBOX_RUN,
      DRAFT_REPLIES,
      { query: 'label:"Houses"', name: 'Ho"uses' },
      { query: 'label:"Zoo"', name: "Zoo" },
    ]);
  });
  it("lists Draft replies also before the labels are read, under a key no search can be", () => {
    expect(folders([])).toEqual([INBOX_RUN, { query: DRAFT_REPLIES.query, name: "Draft replies" }]);
    expect(DRAFT_REPLIES.query).not.toBe(DRAFT_REPLIES.query.trim());
    expect(INBOX_RUN.query).not.toBe(INBOX_RUN.query.trim());
  });
  it("quotes a label with spaces", () => {
    expect(labelQuery("Tax 2026")).toBe('label:"Tax 2026"');
  });
});

describe("draftsFullText", () => {
  it("points to Draft replies", () => {
    expect(draftsFullText(100)).toBe("100 drafts are saved, the most there can be. Discard one under Draft replies to save this.");
    expect(draftsFullText(1)).toBe("1 draft is saved, the most there can be. Discard one under Draft replies to save this.");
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
  const verdict: MailVerdict = { spamOrPhishing: false, assistantInstructions: false, auth: "pass", reason: "" };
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

describe("a mail of another account than Gmail", () => {
  const work = "mail-work_1-a";
  const missing: MailVerdict = { spamOrPhishing: false, assistantInstructions: false, auth: "missing", reason: "" };
  it("names no check that was not made, and does not say that Gmail failed", () => {
    expect(senderCheck(missing, work)).toBe("Sender check: not done for this account");
    expect(senderCheck(missing, "m1")).toBe("Sender check: DMARC missing");
    expect(assistFailure(new BackendRejected("mail-unavailable"), work).text).toBe("The mail account did not answer.");
    expect(storedFailures({ summaryFailure: { cause: "MAILBOX", tries: 0, failedAt: "2026-11-29T08:00:00Z" } }, {}, work).summary?.text).toBe(
      "The summary failed: the mail account did not answer.",
    );
  });
});

describe("storedFailures", () => {
  const at = "2026-11-29T08:00:00Z";
  it("words the stored failure of each part with its cause, and says the assistant stopped trying and from when it tries again", () => {
    expect(storedFailures({ summaryFailure: { cause: "MODEL", tries: 3, failedAt: at }, verdictFailure: { cause: "MAILBOX", tries: 0, failedAt: at } })).toEqual({
      summary: {
        text: "The summary failed: the model did not answer. After 3 failed tries the assistant stopped trying this mail on its own. It tries again on or after 13 Dec 2026.",
        retry: true,
      },
      verdict: { text: "The check failed: Gmail did not answer.", retry: true },
    });
  });

  it("takes the days a failure is kept from the settings", () => {
    expect(storedFailures({ verdictFailure: { cause: "MODEL", tries: 3, failedAt: at } }, { "mail_assist.verdict.ttl_days": 2 }).verdict?.text).toBe(
      "The check failed: the model did not answer. After 3 failed tries the assistant stopped trying this mail on its own. It tries again on or after 1 Dec 2026.",
    );
  });

  it("dates the next try by the day the failure expires, which can be the day after the day it failed", () => {
    // 22:30 local + 14 days is still 13 Dec; the sweep removes the row on 13 or 14 Dec, the prefetch tries after that.
    const late = new Date(2026, 10, 29, 22, 30).toJSON();
    expect(storedFailures({ summaryFailure: { cause: "MODEL", tries: 3, failedAt: late } }).summary?.text).toMatch(/ It tries again on or after 13 Dec 2026\.$/);
  });

  it("offers no retry for a mail too long for the model, gives the limit text only at 3 tries, and nothing without a stored failure", () => {
    expect(storedFailures({ summaryFailure: { cause: "NO_ROOM", tries: 1, failedAt: at } })).toEqual({
      summary: { text: "The summary failed: this mail is too long for the model.", retry: false },
    });
    expect(storedFailures({ summaryFailure: { cause: "NO_ROOM", tries: 3, failedAt: at } })).toEqual({
      summary: {
        text: "The summary failed: this mail is too long for the model. After 3 failed tries the assistant stopped trying this mail on its own. It tries again on or after 13 Dec 2026.",
        retry: false,
      },
    });
    expect(storedFailures({ summary: "s" })).toEqual({});
  });

  it("does not say when it tries again while the prefetch is off", () => {
    expect(storedFailures({ summaryFailure: { cause: "MODEL", tries: 3, failedAt: at } }, { "mail_assist.prefetch": false }).summary?.text).toBe(
      "The summary failed: the model did not answer. After 3 failed tries the assistant stopped trying this mail on its own.",
    );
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

  it("replaces them when a row's subject, sender, date or snippet changed", () => {
    const gone = [{ ...hit("a"), subject: "Gmail did not return this mail" }];
    const fresh = { configured: true, messages: [{ ...hit("a"), from: "Anna <anna@example.com>", subject: "Viewing", date: "2026-12-01T10:00:00Z" }], capped: false };

    expect(unchanged(gone, fresh)).toBe(false);
    expect(unchanged(shown, { configured: true, messages: [{ ...hit("a"), snippet: "Edited" }], next: "1", capped: false })).toBe(false);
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
    const message = { id: "m5", account: "gmail", from: "Sam <s@example.com>", to: "", subject: "Hi", date: "Mon", body: "Line one\n\nline   two", truncated: false, inInbox: false, archived: true, inSpam: false };

    expect(summaryOf(message)).toEqual({ id: "m5", from: "Sam <s@example.com>", subject: "Hi", date: "Mon", snippet: "Line one line two" });
  });
});
