import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { BackendRejected, type MailRunRow } from "../capture/port";
import { ProposalLine, outcomeNote, runRefusal } from "./MailRun";

const row = (over: Partial<MailRunRow>): MailRunRow => ({
  mailId: "m1",
  runId: 1,
  from: "Anna <anna@example.com>",
  subject: "Viewing",
  date: "",
  found: true,
  state: "PROPOSED",
  spam: false,
  ...over,
});
const line = (over: Partial<MailRunRow>) => renderToStaticMarkup(<ProposalLine row={row(over)} assistant="Nova" />);

describe("ProposalLine", () => {
  it("shows the Proposal with its reason", () => {
    const html = line({ proposal: { act: "ARCHIVE", reason: "Booked." } });

    expect(html).toContain("Archive");
    expect(html).toContain("Booked.");
  });

  it("shows an Archive Proposal for spam without a reason and without a separator", () => {
    const html = line({ proposal: { act: "ARCHIVE", reason: "" } });

    expect(html).toContain("Archive");
    expect(html).not.toContain("·");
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
