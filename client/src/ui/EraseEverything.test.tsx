import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { EraseEverything, erasedEverythingText } from "./EraseEverything";

const unused = async () => ({ ok: false as const, problem: "unused" });

describe("EraseEverything", () => {
  it("says what goes and what stays, and keeps its button off until the word is typed", () => {
    const html = renderToStaticMarkup(<EraseEverything onErase={unused} />);

    expect(html).toContain("Type ERASE to confirm.");
    expect(html).toMatch(/aria-label="Erased"[\s\S]*the focus of each day/);
    expect(html).toMatch(/aria-label="Erased"[\s\S]*Every Project and Task[\s\S]*Latest developments/);
    expect(html).toMatch(/aria-label="Kept"[\s\S]*Gmail and the calendar/);
    expect(html).toMatch(/<button type="submit" disabled=""[^>]*>Erase everything<\/button>/);
  });

  it("counts what was erased in words", () => {
    expect(erasedEverythingText({ sessions: 1, messages: 12, facts: 0, relations: 1, disclosures: 2, notebookFiles: 1 })).toBe(
      "Erased 1 Session, 12 Messages, 0 Facts, 1 person, 2 Disclosures and 1 Notebook file. The assistant starts again as for a new user.",
    );
  });
});
