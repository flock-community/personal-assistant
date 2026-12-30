import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { NotebookPages } from "./NotebookPages";

function render(markdown: string, mailQuery?: string): string {
  return renderToStaticMarkup(
    <NotebookPages notebook={{ markdown: "# Notebook\n", pages: [{ title: "Move", kind: "thread", markdown, mailQuery }] }} />,
  );
}

describe("NotebookPages", () => {
  it("shows the backend's mail search after the text of a Thread page, opening in place", () => {
    const html = render("## Move\n\nYou move in May.", '"Move"');

    expect(html).toContain('<a href="#/mail?q=%22Move%22" class="hud-link">Search mail for Move</a>');
    expect(html).toContain('<section data-kind="thread"');
    expect(html.indexOf("Search mail")).toBeGreaterThan(html.indexOf("<h2"));
    expect(html.indexOf("Search mail")).toBeGreaterThan(html.indexOf("You move in May."));
  });

  it("puts the link after the text on a page without a heading too, and shows none without a mail search", () => {
    expect(render("You move in May.", '"Move"').indexOf("Search mail")).toBeGreaterThan(
      render("You move in May.", '"Move"').indexOf("You move"),
    );
    expect(render("## Move\n\nYou move in May.")).not.toContain("Search mail");
  });

  it.each([
    "[see [the boss]](#/mail/abc)",
    "[a\\]b](#/mail/abc)",
    "[x](\\#/mail?q=from%3Aboss)",
    "[x](&#35;/mail?q=from%3Aboss)",
    "[x](&#x23;/mail?q=from%3Aboss)",
    "[x](&num;/mail?q=from%3Aboss)",
    "[x](<#/tasks/t1>)",
    "See [x].\n\n> [x]: #/tasks/t1",
    "See [x].\n\n- [x]: #/tasks/t1",
    "See [x].\n\n[x]: \\#/tasks/t1",
  ])("opens a link the model wrote in a new tab, never in place: %s", (markdown) => {
    const html = render(`## Move\n\n${markdown}`, '"Move"');
    const anchors = (html.match(/<a [^>]*>/g) ?? []).filter((a) => !a.includes("Search mail") && !a.includes("%22Move%22"));

    expect(anchors.length, html).toBeGreaterThan(0);
    for (const anchor of anchors) expect(anchor).toContain('target="_blank"');
  });
});
