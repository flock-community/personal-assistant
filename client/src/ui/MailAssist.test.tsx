import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { MailVerdict } from "../capture/port";
import { DraftPanel, ProposalPanel, VerdictNotice } from "./MailAssist";
import { draftsFullText } from "./mail";

const quiet: MailVerdict = { spamOrPhishing: false, assistantInstructions: false, auth: "pass", authDomain: "example.com", reason: "A personal mail, safe to read." };

const noop = () => undefined;

describe("VerdictNotice", () => {
  it("warns of phishing and a failed sender check as an alert, with a heading per flag, the reason and the DMARC line", () => {
    const html = renderToStaticMarkup(<VerdictNotice verdict={{ ...quiet, spamOrPhishing: true, auth: "fail", reason: "Asks for a password." }} />);

    expect(html).toMatch(/^<div[^>]* aria-live="polite"[^>]*><section role="alert" aria-label="Warning"/);
    expect(html).toMatch(/<h3[^>]*>Possible phishing<\/h3><h3[^>]*>Sender check failed<\/h3>/);
    expect(html).toContain("Asks for a password.");
    expect(html).toContain("Sender check: DMARC fail (example.com)");
  });

  it("warns of instructions for the assistant politely, without an alert", () => {
    const html = renderToStaticMarkup(<VerdictNotice verdict={{ ...quiet, assistantInstructions: true }} />);

    expect(html).toContain("Contains instructions for the assistant");
    expect(html).not.toContain('role="alert"');
  });

  it("warns of a failed sender check alone without the model's all-clear reason, never safe", () => {
    const html = renderToStaticMarkup(<VerdictNotice verdict={{ ...quiet, auth: "fail" }} />);

    expect(html).toContain("Sender check failed");
    expect(html.toLowerCase()).not.toContain("safe");
  });

  it("shows only the sender check without a flag: no warning, no reason, never safe", () => {
    const html = renderToStaticMarkup(<VerdictNotice verdict={quiet} />);

    expect(html).toMatch(/^<div[^>]* aria-live="polite"[^>]*><p class="m-0 font-mono text-xs text-muted">Sender check: DMARC pass \(example.com\)<\/p><\/div>$/);
    expect(html.toLowerCase()).not.toContain("safe");
  });

  it("says that no sender check was done for a mail of another account than Gmail", () => {
    const html = renderToStaticMarkup(<VerdictNotice mailId="mail-work_1-a" verdict={{ ...quiet, auth: "missing", authDomain: undefined }} />);

    expect(html).toContain("Sender check: not done for this account");
    expect(html).not.toContain("DMARC");
  });
});

describe("DraftPanel", () => {
  it("keeps the text in the editor, unsaved, when the drafts are full, and offers no retry", () => {
    const html = renderToStaticMarkup(
      <DraftPanel
        text="Thanks, see you Friday."
        onText={noop}
        instruction=""
        onInstruction={noop}
        failure={{ text: draftsFullText(100) }}
        onRevise={noop}
        onSave={noop}
        onDiscardDraft={noop}
        onAccept={noop}
        onDiscardRevision={noop}
      />,
    );

    expect(html).toMatch(/<textarea[^>]*>Thanks, see you Friday.<\/textarea>/);
    expect(html).toContain('<p role="alert" class="m-0 text-sm text-danger">100 drafts are saved, the most there can be. Discard one under Draft replies to save this.</p>');
    expect(html).not.toContain("Kept until");
    expect(html).not.toContain("Retry");
  });
});

describe("ProposalPanel", () => {
  const actions = { onPropose: noop, onArchive: noop, onReply: noop, onTask: noop, onKeep: noop };

  it("offers to ask for a proposal when there is none", () => {
    const html = renderToStaticMarkup(<ProposalPanel busy={false} {...actions} />);

    expect(html).toContain(">Propose an act</button>");
    expect(html).not.toContain(">Keep");
  });

  it("shows the four acts with the proposed one marked in words, and the reason", () => {
    const html = renderToStaticMarkup(<ProposalPanel proposal={{ act: "REPLY", reason: "Anna asks a question." }} busy={false} {...actions} />);

    expect(html).toContain("Anna asks a question.");
    expect(html).toMatch(/>Archive<\/button>/);
    expect(html).toMatch(/>Reply <span[^>]*>Proposed<\/span><\/button>/);
    expect(html).toMatch(/>Task<\/button>/);
    expect(html).toMatch(/>Keep<\/button>/);
    expect(html).not.toContain(">Propose an act</button>");
  });

  it("leaves an act that cannot be done out, unless it is the proposed one, which stays disabled with the reason", () => {
    const { onArchive: _onArchive, onKeep: _onKeep, ...rest } = actions;
    const html = renderToStaticMarkup(<ProposalPanel proposal={{ act: "ARCHIVE", reason: "Old." }} busy={false} {...rest} />);

    expect(html).toMatch(/<button type="button" aria-disabled="true" aria-describedby="[^"]+"[^>]*>Archive <span[^>]*>Proposed<\/span><\/button>/);
    expect(html).toContain("Archive is proposed, but this mail is not in the inbox.");
    expect(html).not.toContain(">Keep");
    expect(html).toContain(">Task</button>");
  });

  it("says why there is no proposal for a flagged mail, and offers none", () => {
    const html = renderToStaticMarkup(<ProposalPanel flagged proposal={{ act: "REPLY", reason: "Anna asks a question." }} busy={false} {...actions} />);

    expect(html).toContain('<p tabindex="-1" role="status" class="m-0 text-sm text-muted">No act is proposed: the check flagged this mail.</p>');
    expect(html).not.toContain("Propose an act");
    expect(html).not.toContain("Anna asks a question.");
  });

  it("lets the focus land on the proposal once the Propose button is gone", () => {
    const html = renderToStaticMarkup(<ProposalPanel proposal={{ act: "KEEP", reason: "Fine." }} busy={false} {...actions} />);

    expect(html).toMatch(/^<section tabindex="-1" aria-label="Proposal"/);
  });

  it("renders the proposed Archive aria-disabled while an act is sent or its Approval is open", () => {
    const html = renderToStaticMarkup(<ProposalPanel proposal={{ act: "ARCHIVE", reason: "Old." }} busy={false} archiveWaiting {...actions} />);

    expect(html).toMatch(/<button type="button" aria-disabled="true"[^>]*>Archive <span[^>]*>Proposed<\/span><\/button>/);
    expect(html).not.toContain("aria-describedby");
    expect(html).toMatch(/<button type="button" class="[^"]*">Keep<\/button>/);
  });
});
