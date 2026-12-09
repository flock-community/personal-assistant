import { describe, expect, it } from "vitest";
import { AUDIT_HREF, linkPages, parseTarget } from "./audit";

describe("parseTarget", () => {
  it("splits a link to a heading into its page and heading", () => {
    expect(parseTarget("Session 2026-09-16 aaaa#User · 11111111")).toEqual({
      title: "Session 2026-09-16 aaaa",
      heading: "User · 11111111",
    });
  });

  it("reads a link without a heading as the page alone", () => {
    expect(parseTarget("Index")).toEqual({ title: "Index" });
  });
});

describe("linkPages", () => {
  const titles = new Set(["Session 2026-09-16 aaaa", "Thread House move 7a7a"]);

  it("turns a link to a known page into a Markdown link", () => {
    expect(linkPages("- [[Thread House move 7a7a]]", titles)).toBe(
      `- [Thread House move 7a7a](${AUDIT_HREF}Thread%20House%20move%207a7a)`,
    );
  });

  it("labels a link to a heading with the page and the heading", () => {
    expect(linkPages("[[Session 2026-09-16 aaaa#User · 11111111]]", titles)).toBe(
      `[Session 2026-09-16 aaaa › User · 11111111](${AUDIT_HREF}${encodeURIComponent("Session 2026-09-16 aaaa#User · 11111111")})`,
    );
  });

  it("labels a link with its text after the bar, and links the page before it", () => {
    expect(linkPages("- [[Session 2026-09-16 aaaa|House move]] · 16 Sep", titles)).toBe(
      `- [House move](${AUDIT_HREF}${encodeURIComponent("Session 2026-09-16 aaaa")}) · 16 Sep`,
    );
  });

  it("leaves a link to no page as written", () => {
    expect(linkPages("said [[nothing here]]", titles)).toBe("said [[nothing here]]");
  });
});
