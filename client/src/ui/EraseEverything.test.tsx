import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { EraseEverything, erasedEverythingText } from "./EraseEverything";

const unused = async () => ({ ok: false as const, problem: "unused" });

describe("EraseEverything", () => {
  it("says what goes and what stays, and keeps its button off until the word is typed", () => {
    const html = renderToStaticMarkup(<EraseEverything onErase={unused} />);

    expect(html).toContain("Type ERASE to confirm.");
    expect(html).toMatch(/aria-label="Erased"[\s\S]*the focus of each day/);
    expect(html).toMatch(/aria-label="Erased"[\s\S]*Every Project, Task and Subtask[\s\S]*Latest developments/);
    expect(html).toMatch(/aria-label="Erased"[\s\S]*Every Event in your Calendars[\s\S]*aria-label="Kept"[\s\S]*The Calendars, without their Events/);
    expect(html).toMatch(/aria-label="Kept"[\s\S]*the Modes/);
    expect(html).toMatch(/aria-label="Kept"[\s\S]*notes the assistant wrote in the Vault, unless you tick the box/);
    expect(html).toMatch(/aria-label="Kept"[\s\S]*Text a Mail Inbox Run added to a note that was already there, also if you tick the box/);
    expect(html).toMatch(/<input[^>]*type="checkbox"(?![^>]*checked)[^>]*>[\s\S]*Also erase the notes the assistant wrote in the Vault/);
    expect(html).toContain("the text it added is taken out");
    expect(html).toMatch(/<button type="submit" disabled=""[^>]*>Erase everything<\/button>/);
  });

  it("counts what was erased in words", () => {
    expect(erasedEverythingText({ sessions: 1, messages: 12, facts: 0, relations: 1, disclosures: 2, notebookFiles: 1, vaultNotes: 0, vaultNotesKept: 0 })).toBe(
      "Erased 1 Session, 12 Messages, 0 Facts, 1 person, 2 Disclosures and 1 Notebook file. The assistant starts again as for a new user.",
    );
  });

  it("counts the Vault notes it erased and says how many stayed", () => {
    expect(erasedEverythingText({ sessions: 1, messages: 2, facts: 0, relations: 0, disclosures: 3, notebookFiles: 0, vaultNotes: 2, vaultNotesKept: 1 })).toBe(
      "Erased 1 Session, 2 Messages, 0 Facts, 0 people, 3 Disclosures, 0 Notebook files and 2 Vault notes. 1 note the assistant wrote in the Vault stayed, because it was changed since or could not be removed. The assistant starts again as for a new user.",
    );
  });
});
