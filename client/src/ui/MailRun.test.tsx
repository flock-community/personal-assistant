import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { BackendRejected, type MailRunRow } from "../capture/port";
import {
  ProposalLine,
  applyRefusal,
  informRefusal,
  offersReportSpam,
  outcomeNote,
  runRefusal,
  shownHost,
  textRows,
  undoRefusal,
  unsubscribeOf,
} from "./MailRun";

const row = (over: Partial<MailRunRow>): MailRunRow => ({
  mailId: "m1",
  runId: 1,
  from: "Anna <anna@example.com>",
  subject: "Viewing",
  date: "",
  found: true,
  state: "PROPOSED",
  proposals: [],
  applied: [],
  spam: false,
  ...over,
});
const line = (over: Partial<MailRunRow>) => renderToStaticMarkup(<ProposalLine row={row(over)} assistant="Nova" />);

describe("ProposalLine", () => {
  it("says nothing for what the headline and the form already say", () => {
    expect(line({ proposals: [{ act: "ARCHIVE", reason: "" }] })).toBe("");
    expect(line({ proposals: [{ act: "KEEP", reason: "" }] })).toBe("");
    expect(line({ spam: true, proposals: [{ act: "ARCHIVE", reason: "" }] })).toBe("");
    const unsubscribe = [{ act: "UNSUBSCRIBE" as const, reason: "", link: "https://lists.example.org/u" }];
    expect(line({ proposals: unsubscribe })).toBe(""); // the button says where it opens
    const form = line({
      proposals: [
        { act: "WAITING_FOR", reason: "You wrote the last message.", title: "Waiting for Anna" },
        { act: "TASK", reason: "Pay.", title: "Pay" },
        { act: "REPLY", reason: "Anna asks.", draft: "Hi" },
        { act: "INFORM", reason: "News.", note: "Projects/House.md", text: "x" },
        { act: "ARCHIVE", reason: "Booked." },
      ],
    });
    expect(form).toBe("");
  });

  it("shows the reason of an Archive or Keep alone", () => {
    const html = line({ proposals: [{ act: "ARCHIVE", reason: "Booked." }] });

    expect(html).toContain("Booked.");
    expect(html).not.toContain("Proposal");
  });

  it("names the assistant on a mail that instructs it, with a help line, at the headline's size", () => {
    const html = line({ state: "INSTRUCTING" });

    expect(html).toContain("Nova does not process this mail.");
    expect(html).toContain("text-lg");
    expect(html).toContain("Read it yourself, then archive or skip it.");
  });

  it("says that a Proposal could not be made, without a cause", () => {
    expect(line({ state: "NO_PROPOSAL", failure: "MODEL" })).toContain("No Proposal could be made.");
  });

  it("says why a mail has no verdict", () => {
    const html = line({ state: "NO_VERDICT", failure: "MAILBOX" });

    expect(html).toContain("No Proposal");
    expect(html).toContain("Gmail did not answer.");
  });
});

describe("shownHost", () => {
  it("keeps a short host and cuts a long one at its start, so the end stays", () => {
    expect(shownHost("lists.example.org")).toBe("lists.example.org");
    const long = `${"a".repeat(200)}.example.org`;
    const shown = shownHost(long);
    expect(shown.length).toBe(40);
    expect(shown.startsWith("…")).toBe(true);
    expect(shown.endsWith(".example.org")).toBe(true);
  });

  it("offers a link that is not https nowhere", () => {
    for (const link of ["javascript:alert(1)", "http://lists.example.org/u", "data:text/html,x", ""]) {
      const unsubscribe = row({ proposals: [{ act: "UNSUBSCRIBE", reason: "", link }] });
      expect(unsubscribeOf(unsubscribe), link).toBeUndefined();
    }
    const good = row({ proposals: [{ act: "UNSUBSCRIBE", reason: "", link: "https://lists.example.org/u" }] });
    expect(unsubscribeOf(good)).toBe("https://lists.example.org/u");
  });
});

describe("outcomeNote", () => {
  it("says nothing for a run that is done and why an unfinished one is", () => {
    expect(outcomeNote({ endedAt: "x", outcome: "DONE", running: false })).toBeUndefined();
    expect(outcomeNote({ endedAt: "x", outcome: "STOPPED", running: false })).toContain("take any mail left");
    expect(outcomeNote({ endedAt: undefined, outcome: undefined, running: false })).toContain("did not finish");
    expect(outcomeNote({ endedAt: undefined, outcome: undefined, running: true })).toBeUndefined();
  });
});

describe("runRefusal", () => {
  it("words each refusal and falls back to a general line", () => {
    expect(runRefusal(new BackendRejected("mail-run-turn", undefined))).toContain("A reply is running");
    expect(runRefusal(new BackendRejected("mail-run-off", undefined))).toContain("off");
    expect(runRefusal(new Error("boom"))).toBe("The run could not start.");
  });
});

describe("applyRefusal", () => {
  it("does not blame the titles for every failure", () => {
    expect(applyRefusal(new BackendRejected("invalid-fields", ""))).toContain("titles");
    expect(applyRefusal(new BackendRejected("mail-run-apply-refused", ""))).toContain("already");
    const failed = applyRefusal(new BackendRejected("mail-run-apply-failed", ""));
    expect(failed).toContain("none was kept");
    expect(failed).not.toContain("titles");
  });

  it("points to Draft replies when the drafts are at their cap, and says nothing was deleted", () => {
    const full = applyRefusal(new BackendRejected("mail-run-drafts-full", ""));

    expect(full).toContain("Draft replies");
    expect(full).toContain("no draft was deleted");
  });
});

describe("undoRefusal", () => {
  it("tells the user to bring an archived Project back, and otherwise to try again", () => {
    expect(undoRefusal(new BackendRejected("mail-run-undo-archived", ""))).toContain("Bring the Project back");
    expect(undoRefusal(new BackendRejected("mail-run-undo-failed", ""))).toContain("Try again");
  });

  it("says a Linked Task was not removed and to delete it in Tasks", () => {
    expect(undoRefusal(new BackendRejected("mail-run-undo-linked", ""))).toContain("was not removed");
  });
});

describe("offersReportSpam", () => {
  it("is off for an archived and an applied row, whose Undo would open the row or leave the Tasks", () => {
    expect(offersReportSpam("ARCHIVED")).toBe(false);
    expect(offersReportSpam("APPLIED")).toBe(false);
  });

  it("is on for an open, kept, skipped and reported row", () => {
    expect([undefined, "KEPT", "SKIPPED", "SPAM"].map((closed) => offersReportSpam(closed as MailRunRow["closed"]))).toEqual([
      true,
      true,
      true,
      true,
    ]);
  });
});

describe("Inform text", () => {
  it("fits the text box to the text, counting wrapped lines, between 3 and 16 rows", () => {
    expect(textRows("short")).toBe(3);
    expect(textRows("one\ntwo\nthree\nfour\nfive")).toBe(6);
    expect(textRows("x".repeat(130))).toBe(4);
    expect(textRows("line\n".repeat(40))).toBe(16);
  });

  it("does not name Gmail when the Vault failed", () => {
    expect(informRefusal(new BackendRejected("mail-act-failed", ""))).toContain("Vault");
    expect(informRefusal(new BackendRejected("mail-act-refused", ""))).not.toContain("Gmail");
  });
});

describe("Inform refusals", () => {
  it("does not say the text was changed when Inform is refused", () => {
    expect(informRefusal(new BackendRejected("mail-inform-refused", ""))).not.toContain("text was changed");
    expect(informRefusal(new BackendRejected("mail-inform-refused", ""))).toContain("Untick Inform, or change the note or the text.");
    expect(informRefusal(new BackendRejected("mail-unavailable", ""))).toContain("cannot be read");
  });
});
