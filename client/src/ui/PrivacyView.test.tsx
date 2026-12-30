import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { Disclosure } from "../capture/port";
import { DisclosureEntry } from "./DisclosureList";
import { PrivacyView } from "./PrivacyView";

const noop = () => undefined;
const sent: Disclosure = {
  disclosureId: "d1",
  connector: "gmail",
  tool: "archive_message",
  arguments: '{"message_id":"m1"}',
  approvalId: "a1",
  choice: "ONCE",
  disclosedAt: "2026-11-26T10:00:00Z",
};

describe("the Privacy view", () => {
  it("says which always Approval is for the Mail tab button and which for the assistant, and can revoke each", () => {
    const html = renderToStaticMarkup(
      <PrivacyView
        disclosures={[]}
        standing={[
          { standingId: "s1", connector: "gmail", tool: "archive_message", origin: "BUTTON", grantedAt: "2026-11-26T10:00:00Z" },
          { standingId: "s2", connector: "gmail", tool: "search_messages", origin: "MODEL", grantedAt: "2026-11-26T10:00:00Z" },
        ]}
        onRevoke={noop}
        onErase={noop}
        onOpenErase={noop}
      />,
    );

    expect(html).toContain("gmail · archive_message · Mail tab button");
    expect(html).toContain("gmail · search_messages · Assistant");
    expect(html).toContain('aria-label="Revoke gmail archive_message for the Mail tab button"');
    expect(html).toContain('aria-label="Revoke gmail search_messages for the assistant"');
  });
});

describe("the label of a Mail Inbox Run", () => {
  it("names the Mail inbox run, not the Mail tab, for its standing Approval and its Disclosures", () => {
    const html = renderToStaticMarkup(
      <PrivacyView
        disclosures={[]}
        standing={[{ standingId: "s3", connector: "gmail", tool: "label_assistant", origin: "BUTTON", grantedAt: "2026-12-08T10:00:00Z" }]}
        onRevoke={noop}
        onErase={noop}
        onOpenErase={noop}
      />,
    );

    expect(html).toContain("gmail · label_assistant · Mail inbox run");
    expect(html).toContain('aria-label="Revoke gmail label_assistant for the Mail inbox run"');
    expect(renderToStaticMarkup(<DisclosureEntry disclosure={{ ...sent, tool: "label_assistant" }} />)).toContain(
      "Sent to gmail · label_assistant · Mail inbox run",
    );
  });
});

describe("DisclosureEntry", () => {
  it("names the Mail tab for a button act, which has no Session", () => {
    expect(renderToStaticMarkup(<DisclosureEntry disclosure={sent} />)).toContain("Sent to gmail · archive_message · Mail tab");
    expect(renderToStaticMarkup(<DisclosureEntry disclosure={{ ...sent, connector: "mail-work" }} />)).toContain("Sent to mail-work · archive_message · Mail tab");
  });

  it("keeps the label of a Sync's send, which also has no Session, and of a call in a Session", () => {
    const sync = renderToStaticMarkup(<DisclosureEntry disclosure={{ ...sent, connector: "acme", tool: "close" }} />);
    const session = renderToStaticMarkup(<DisclosureEntry disclosure={{ ...sent, sessionId: "s1", replyId: "r1" }} />);

    expect(sync).toContain("Sent to acme · close</span>");
    expect(sync).not.toContain("Mail tab");
    expect(session).not.toContain("Mail tab");
  });
});
