import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { MailVerdict } from "../capture/port";
import { DraftPanel, VerdictNotice } from "./MailAssist";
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
    expect(html).toContain('<p role="alert" class="m-0 text-sm text-danger">100 drafts are saved, the most there can be. Discard one to save this.</p>');
    expect(html).not.toContain("Kept until");
    expect(html).not.toContain("Retry");
  });
});
