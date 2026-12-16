import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { BackendRejected, type MailRunRow } from "../capture/port";
import {
  ProposalLine,
  applyRefusal,
  httpsHost,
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
  it("shows the Proposal with its reason", () => {
    const html = line({ proposals: [{ act: "ARCHIVE", reason: "Booked." }] });

    expect(html).toContain("Archive");
    expect(html).toContain("Booked.");
  });

  it("shows an Archive Proposal for spam without a reason and without a separator", () => {
    const html = line({ proposals: [{ act: "ARCHIVE", reason: "" }] });

    expect(html).toContain("Archive");
    expect(html).not.toContain("·");
  });

  it("leaves the Task and Waiting-for to their own form and shows the others", () => {
    const html = line({
      proposals: [
        { act: "WAITING_FOR", reason: "You wrote the last message.", title: "Waiting for Anna", due: "2026-09-29" },
        { act: "TASK", reason: "Pay.", title: "Pay", due: undefined },
        { act: "ARCHIVE", reason: "" },
      ],
    });

    expect(html).not.toContain("Archive"); // the checkbox of the form is its Archive
    expect(html).not.toContain("Waiting for");
    expect(html).not.toContain("Pay");
  });

  it("offers Archive and Report spam as the Proposal of a flagged mail", () => {
    const html = line({ spam: true, proposals: [{ act: "ARCHIVE", reason: "" }] });

    expect(html).toContain("Archive or Report spam");
    expect(line({ proposals: [{ act: "ARCHIVE", reason: "Booked." }] })).not.toContain("Report spam");
  });

  it("leaves the Reply to the form of its own, with its Archive as the checkbox of that form", () => {
    const html = line({ proposals: [{ act: "REPLY", reason: "Anna asks." }, { act: "ARCHIVE", reason: "" }] });

    expect(html).not.toContain("Reply");
    expect(html).not.toContain("Archive");
  });

  it("leaves Inform to its own form: its note and text are edited there, and Archive is its checkbox", () => {
    const html = line({
      proposals: [
        { act: "INFORM", reason: "News.", note: "Projects/House.md", text: "### 2026-09-24 Offer" },
        { act: "ARCHIVE", reason: "" },
      ],
    });

    expect(html).not.toContain("Archive");
    expect(html).not.toContain("Projects/House.md");
  });

  it("names the assistant on a mail that instructs it, and shows no Proposal", () => {
    const html = line({ state: "INSTRUCTING" });

    expect(html).toContain("Nova does not process this mail.");
    expect(html).not.toContain("Proposal");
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

describe("httpsHost", () => {
  it("is the host of an https link and nothing for any other link", () => {
    expect(httpsHost("https://lists.example.org/u?id=1")).toBe("lists.example.org");
    for (const link of ["javascript:alert(1)", "data:text/html,x", "http://lists.example.org/u", "", undefined, "not a url"]) {
      expect(httpsHost(link), String(link)).toBeUndefined();
    }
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

  it("shows the end of a long host in the Proposal line", () => {
    const link = `https://${"a".repeat(200)}.example.org/u`;
    const html = line({ proposals: [{ act: "UNSUBSCRIBE", reason: "", link }] });

    expect(html).toContain("example.org in your browser");
    expect(html).toContain(`title="${"a".repeat(200)}.example.org"`);
    expect(html.replace(/title="[^"]*"/, "")).not.toContain("a".repeat(100));
  });

  it("gives a link that is not https to neither the href nor the line", () => {
    for (const link of ["javascript:alert(1)", "http://lists.example.org/u", "data:text/html,x", ""]) {
      const unsubscribe = row({ proposals: [{ act: "UNSUBSCRIBE", reason: "", link }] });
      expect(unsubscribeOf(unsubscribe), link).toBeUndefined();
      expect(line({ proposals: unsubscribe.proposals })).not.toContain("Unsubscribe");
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
