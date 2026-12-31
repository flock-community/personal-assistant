import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { CHORE_ANSWER, Markdown } from "./Markdown";

function render(text: string): string {
  return renderToStaticMarkup(<Markdown text={text} />);
}

describe("Markdown", () => {
  it("renders bold text and a list", () => {
    const html = render("**Note**\n\n- one\n- two");

    expect(html).toContain("<strong>Note</strong>");
    expect(html).toMatch(/<ul[^>]*>\s*<li>one<\/li>\s*<li>two<\/li>\s*<\/ul>/);
  });

  it("renders raw HTML as text, not as an element", () => {
    const html = render("before <script>alert(1)</script> after");

    expect(html).not.toContain("<script>");
    expect(html).toContain("&lt;script&gt;alert(1)&lt;/script&gt;");
  });

  it("opens a mail in place in the answer of a Chore only", () => {
    const text = "[mail](#/mail/m1) https://example.org";
    const answer = renderToStaticMarkup(<Markdown text={text} components={CHORE_ANSWER} />);

    expect(answer.match(/target="_blank"/g)).toHaveLength(1);
    expect(render(text).match(/target="_blank"/g)).toHaveLength(2);
  });

  it("opens links in a new tab without passing the opener", () => {
    const html = render("[issues](https://example.org/issues)");

    expect(html).toContain('href="https://example.org/issues"');
    expect(html).toContain('target="_blank"');
    expect(html).toContain('rel="noopener noreferrer"');
  });

  it("links a bare URL", () => {
    const html = render("Tell them at https://example.org/issues.");

    expect(html).toMatch(/<a [^>]*href="https:\/\/example\.org\/issues"[^>]*>https:\/\/example\.org\/issues<\/a>\./);
  });

  it("renders no image element, so nothing is fetched from an address the model wrote", () => {
    const html = render("![x](https://example.invalid/leak?d=secret)");

    expect(html).not.toContain("<img");
    expect(html).not.toContain("example.invalid");
    expect(html).toContain("[image: x]");
  });

  it("drops javascript: links", () => {
    const html = render("[x](javascript:alert(1))");

    expect(html).not.toContain("javascript:");
  });
});
