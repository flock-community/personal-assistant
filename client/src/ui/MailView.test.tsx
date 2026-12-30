import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { MailAccount } from "../capture/port";
import { AccountSwitch } from "./MailView";

const gmail: MailAccount = { id: "gmail", name: "Gmail", labels: true, archive: true, spam: true };
const work: MailAccount = { id: "mail-work", name: "work", address: "me@example.org", labels: false, archive: false, spam: false };
const shown = (accounts: MailAccount[], selected?: string) =>
  renderToStaticMarkup(<AccountSwitch accounts={accounts} selected={selected} onSelect={() => {}} />);

describe("the switch between mail accounts", () => {
  it("is not there with one account or none", () => {
    expect(shown([gmail], "gmail")).toBe("");
    expect(shown([])).toBe("");
  });

  it("names each account, with its address, and marks the one that is shown", () => {
    const tabs = shown([gmail, work], "mail-work");

    expect(tabs).toContain('aria-label="Mail accounts"');
    expect(tabs.match(/role="tab"/g)).toHaveLength(2);
    expect(tabs).toContain("me@example.org");
    expect(/aria-selected="true"[^>]*>work/.test(tabs)).toBe(true);
  });
});
