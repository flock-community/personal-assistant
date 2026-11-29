import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { ApprovalChoice, MailActOutcome } from "../capture/port";
import { MailActsPanel, actFailure, mailActController, type MailAct, type MailActState, type MailActsView } from "./MailActs";
import { BackendRejected } from "../capture/port";

const noop = () => undefined;
const asking: MailActOutcome = {
  status: "APPROVAL_NEEDED",
  connector: "gmail",
  tool: "archive_message",
  arguments: '{"message_id":"m1"}',
  offered: ["ONCE", "ALWAYS", "DENY"],
};
const view = (over: Partial<MailActsView>): MailActsView => ({
  inInbox: true,
  archived: false,
  archivedHere: false,
  state: { kind: "idle" },
  archive: noop,
  unarchive: noop,
  answer: noop,
  retry: noop,
  ...over,
});
const panel = (over: Partial<MailActsView>, next = true) =>
  renderToStaticMarkup(<MailActsPanel acts={view(over)} onNext={next ? noop : undefined} />);

describe("MailActsPanel", () => {
  it("offers Archive on a mail in the inbox, and no Move to inbox", () => {
    const html = panel({});

    expect(html).toContain(">Archive</button>");
    expect(html).not.toContain("Move to inbox");
    expect(html).not.toContain("Undo");
  });

  it("offers Move to inbox on an archived mail, and no Archive", () => {
    const html = panel({ inInbox: false, archived: true });

    expect(html).toContain(">Move to inbox</button>");
    expect(html).not.toContain(">Archive</button>");
  });

  it("offers no Move to inbox for a mail the backend does not call archived: in Trash, Spam or Drafts", () => {
    const html = panel({ inInbox: false, archived: false });

    expect(html).not.toContain("Move to inbox");
    expect(html).not.toContain(">Archive</button>");
  });

  it("keeps Undo and Next mail as buttons after an archive, and announces it", () => {
    const html = panel({ inInbox: false, archivedHere: true, state: { kind: "done", text: "Archived. The mail is still in All Mail." } });

    expect(html).toContain(">Undo</button>");
    expect(html).toContain(">Next mail</button>");
    expect(html).not.toContain("Move to inbox");
    expect(html).toContain('role="status"');
    expect(html).toContain("Archived. The mail is still in All Mail.");
  });

  it("keeps the empty status region in the accessibility tree", () => {
    const html = panel({});

    expect(html).toMatch(/<p role="status" class="[^"]*"><\/p>/);
    expect(html).not.toMatch(/<p role="status" class="[^"]*empty:hidden/);
  });

  it("shows no Next mail when there is no next mail", () => {
    const html = panel({ inInbox: false, archivedHere: true }, false);

    expect(html).toContain(">Undo</button>");
    expect(html).not.toContain("Next mail");
  });

  it("asks in place with the header of the chat's Approval card, the exact arguments and only the offered choices", () => {
    const html = panel({ state: { kind: "asking", outcome: asking } });

    expect(html).toMatch(/<section tabindex="-1" aria-label="Approval request"/);
    expect(html).toContain('<span aria-hidden="true" class="approval-glyph"></span>');
    expect(html).toContain('<span class="hud-chip hud-chip-warn">Outward Act</span>');
    expect(html).toContain("An Outward Act changes something outside this machine.");
    expect(html).toContain("<strong>gmail</strong>");
    expect(html).toContain("<strong>archive_message</strong>");
    expect(html).toContain("&quot;message_id&quot;: &quot;m1&quot;");
    expect(html).toContain(">Allow once</button>");
    expect(html).toContain(">Always allow</button>");
    expect(html).toContain(">Deny</button>");
    expect(html).not.toContain("Allow for this Session");
    expect(html).not.toContain("not offered");
  });

  it("keeps the Approval in place with its choices disabled while the answer is sent", () => {
    const html = panel({ state: { kind: "busy", outcome: asking } });

    expect(html).toContain('aria-label="Approval request"');
    expect(html).toMatch(/<button type="button" disabled=""[^>]*>Allow once<\/button>/);
    expect(html).toMatch(/<button type="button" disabled=""[^>]*>Deny<\/button>/);
    expect(html).toContain("Sending…");
  });

  it("says why Always allow is missing for a flagged mail and for a mail that was not checked", () => {
    const flagged = panel({ state: { kind: "asking", outcome: { ...asking, offered: ["ONCE", "DENY"], alwaysWithheld: "FLAGGED" } } });
    const unchecked = panel({ state: { kind: "asking", outcome: { ...asking, offered: ["ONCE", "DENY"], alwaysWithheld: "UNCHECKED" } } });

    expect(flagged).not.toContain("Always allow</button>");
    expect(flagged).toContain("Always allow is not offered: the check flagged this mail or its sender.");
    expect(unchecked).toContain("Always allow is not offered: this mail was not checked yet.");
  });

  it("shows a failure as an alert with Retry", () => {
    const html = panel({ state: { kind: "failed", text: "Gmail did not answer." } });

    expect(html).toContain('<p role="alert" class="m-0 text-sm text-danger">Gmail did not answer.</p>');
    expect(html).toContain(">Retry</button>");
  });

  it("shows a refusal without Retry, as asking again gives the same answer", () => {
    const html = panel({ state: { kind: "failed", text: "Gmail refused the change.", noRetry: true } });

    expect(html).toContain('<p role="alert" class="m-0 text-sm text-danger">Gmail refused the change.</p>');
    expect(html).not.toContain("Retry");
  });
});

/** The controller of the hook, with the state, the calls and the focus requests recorded. */
function controlled(answers: (MailActOutcome | Error)[]) {
  let state: MailActState = { kind: "idle" };
  const sent: { act: MailAct; choice?: ApprovalChoice }[] = [];
  const focused: string[] = [];
  const done: MailAct[] = [];
  const controller = mailActController({
    onAct: async (act, choice) => {
      sent.push({ act, choice });
      const answer = answers.shift()!;
      if (answer instanceof Error) throw answer;
      return answer;
    },
    state: () => state,
    setState: (next) => {
      state = next;
    },
    focus: (target) => void focused.push(target),
    onDone: (act) => void done.push(act),
  });
  return { controller, sent, focused, done, state: () => state };
}

describe("mailActController", () => {
  it("moves the focus to the Approval when one is needed, and to the panel after done, denied and failed", async () => {
    const run = controlled([asking, { ...asking, status: "DONE" }, asking, { ...asking, status: "DENIED" }, new BackendRejected("mail-unavailable")]);

    await run.controller.start("archive");
    expect(run.state().kind).toBe("asking");
    expect(run.focused).toEqual(["approval"]);

    await run.controller.answer("ONCE");
    expect(run.state()).toEqual({ kind: "done", text: "Archived. The mail is still in All Mail." });
    expect(run.done).toEqual(["archive"]);
    expect(run.focused).toEqual(["approval", "panel"]);

    await run.controller.start("unarchive");
    await run.controller.answer("DENY");
    expect(run.state()).toEqual({ kind: "done", text: "Denied. Nothing was changed." });
    expect(run.focused.slice(2)).toEqual(["approval", "panel"]);

    await run.controller.start("archive");
    expect(run.state().kind).toBe("failed");
    expect(run.focused.at(-1)).toBe("panel");
  });

  it("keeps the Approval while the answer is sent", async () => {
    const run = controlled([asking, { ...asking, status: "DONE" }]);
    await run.controller.start("archive");

    const answering = run.controller.answer("ONCE");
    expect(run.state()).toEqual({ kind: "busy", outcome: asking });
    await answering;
  });

  it("starts no second act while one is sent or its Approval is open, as the proposal's Archive would", async () => {
    const run = controlled([asking]);

    const first = run.controller.start("archive");
    await run.controller.start("archive");
    await first;
    await run.controller.start("archive");
    await run.controller.start("unarchive");

    expect(run.sent).toEqual([{ act: "archive", choice: undefined }]);
    expect(run.state()).toEqual({ kind: "asking", outcome: asking });
  });

  it("retries a refused choice by asking again with no choice", async () => {
    const run = controlled([asking, new BackendRejected("approval-choice-not-offered"), { ...asking, offered: ["ONCE", "DENY"] }]);
    await run.controller.start("archive");
    await run.controller.answer("ALWAYS");
    expect(run.state().kind).toBe("failed");

    await run.controller.retry();

    expect(run.sent.at(-1)).toEqual({ act: "archive", choice: undefined });
    expect(run.state().kind).toBe("asking");
  });

  it("offers no Retry after Gmail or the Connector refused the call, and a retry sends nothing", async () => {
    const run = controlled([asking, new BackendRejected("mail-act-refused")]);
    await run.controller.start("unarchive");
    await run.controller.answer("ONCE");
    expect(run.state()).toMatchObject({ kind: "failed", noRetry: true });

    await run.controller.retry();

    expect(run.sent).toHaveLength(2);
  });

  it("retries any other failure with the same act and choice", async () => {
    const run = controlled([asking, new BackendRejected("mail-unavailable"), { ...asking, status: "DONE" }]);
    await run.controller.start("archive");
    await run.controller.answer("ONCE");

    await run.controller.retry();

    expect(run.sent.at(-1)).toEqual({ act: "archive", choice: "ONCE" });
  });
});

describe("actFailure", () => {
  it("says the change may have been made when the call failed after its Disclosure", () => {
    expect(actFailure(new BackendRejected("mail-act-failed"))).toBe("The change may have been made. Check the mail in Gmail before you try again.");
    expect(actFailure(new BackendRejected("mail-unavailable"))).toBe("Gmail did not answer. Nothing was changed.");
    expect(actFailure(new BackendRejected("approval-choice-not-offered"))).toBe("That choice is not offered for this mail. Nothing was changed.");
  });

  it("says nothing was changed when Gmail or the Connector refused the call, as for a mail in Trash", () => {
    expect(actFailure(new BackendRejected("mail-act-refused"))).toBe("Gmail refused the change, for example because the mail is in Trash, Spam or Drafts. Nothing was changed.");
  });
});
