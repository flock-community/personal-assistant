import { describe, expect, it } from "vitest";
import { closeOpenMarkdown } from "./partial-markdown";

describe("closeOpenMarkdown", () => {
  it.each([
    ["bold while its words are still arriving", "I think **this is the", "I think **this is the**"],
    ["bold with a space streamed after the last word", "I think **this ", "I think **this**"],
    ["emphasis", "an *open", "an *open*"],
    ["underscore emphasis", "an _open", "an _open_"],
    ["strong and emphasis together", "***both", "***both***"],
    ["emphasis inside strong", "**strong *and", "**strong *and***"],
    ["strikethrough", "~~gone", "~~gone~~"],
    ["inline code", "run `npm te", "run `npm te`"],
    ["a double-backtick span", "run ``a ` b", "run ``a ` b``"],
  ])("closes %s", (_, streamed, rendered) => {
    expect(closeOpenMarkdown(streamed)).toBe(rendered);
  });

  it.each([
    ["closed markup", "a **b** and *c* and `d`"],
    ["a bullet", "Options:\n* first\n* sec"],
    ["a multiplication", "2 * 3 is six"],
    ["snake_case", "call my_function_name"],
    ["plain text", "nothing to close"],
    ["an escaped marker", "a \\*literal"],
    ["markers inside inline code", "`a ** b`"],
  ])("leaves %s as it is", (_, text) => {
    expect(closeOpenMarkdown(text)).toBe(text);
  });

  it("drops an opener with nothing after it yet, rather than rendering four asterisks", () => {
    expect(closeOpenMarkdown("Here it comes: **")).toBe("Here it comes:");
    expect(closeOpenMarkdown("Here **it** comes *")).toBe("Here **it** comes");
    expect(closeOpenMarkdown("Now ***")).toBe("Now");
  });

  it("closes an open fence, and not the emphasis inside it", () => {
    expect(closeOpenMarkdown("```ts\nconst a = **b")).toBe("```ts\nconst a = **b\n```");
    expect(closeOpenMarkdown("```\ncode\n```\nafter **bold")).toBe("```\ncode\n```\nafter **bold**");
  });

  it("shows a link whose address is still arriving as its text", () => {
    expect(closeOpenMarkdown("see [the docs](https://exa")).toBe("see the docs");
    expect(closeOpenMarkdown("see [the do")).toBe("see the do");
    expect(closeOpenMarkdown("see [the docs](https://example.com) now")).toBe("see [the docs](https://example.com) now");
  });

  it("closes only in the last paragraph: markup does not cross a blank line", () => {
    expect(closeOpenMarkdown("a **stray\n\nand *new")).toBe("a **stray\n\nand *new*");
  });
});
