import { describe, expect, it } from "vitest";
import type { ErasableFact } from "../capture/port";
import { afterErase, chosen, confirmText, eraseCommand, erasedText, foundFacts, initialEraseState, toggle, validity } from "./erase";

function fact(factId: string, statement: string, validTo?: string): ErasableFact {
  return { factId, statement, provenance: "ASSERTED", validFrom: "2026-09-20T08:00:00Z", validTo };
}

const mary = fact("f1", "Mary lives in Lisbon.");
const bakery = fact("f2", "Mary works at a bakery.");
const old = fact("f3", "Mary lives in Porto.", "2026-10-01T00:00:00Z");

describe("eraseCommand", () => {
  it("reads the request after /erase, and nothing else as a command", () => {
    expect(eraseCommand("/erase what I said about Mary")).toBe("what I said about Mary");
    expect(eraseCommand("  /ERASE  Mary  ")).toBe("Mary");
    expect(eraseCommand("/erase")).toBe("");
    expect(eraseCommand("/erased")).toBeUndefined();
    expect(eraseCommand("please /erase Mary")).toBeUndefined();
    expect(eraseCommand("erase what I said about Mary")).toBeUndefined();
  });
});

describe("the erase confirmation", () => {
  it("selects nothing the user did not select, and confirms only the chosen Facts in the order found", () => {
    let state = foundFacts([mary, bakery, old]);
    expect(chosen(state)).toEqual([]);

    state = toggle(toggle(toggle(state, "f3"), "f1"), "f3");

    expect(chosen(state)).toEqual([mary]);
    state = toggle(state, "f2");
    expect(chosen(state)).toEqual([mary, bakery]);
  });

  it("takes the erased Facts out of the list and says how many were erased", () => {
    const state = afterErase({ ...toggle(foundFacts([mary, bakery]), "f1"), confirming: true }, ["f1"]);

    expect(state).toEqual({ found: [bakery], selected: [], confirming: false, erased: 1 });
    expect(erasedText(1)).toBe("Erased 1 Fact. It is gone from Recall, the Audit and the Notebook.");
    expect(erasedText(0)).toContain("Nothing was erased");
  });

  it("says when a superseded Fact was true, and asks before an act that cannot be undone", () => {
    expect(validity(mary)).toBe("Since 2026-09-20");
    expect(validity(old)).toBe("2026-09-20 to 2026-10-01, superseded");
    expect(confirmText(1)).toBe("Erase this Fact? This cannot be undone.");
    expect(confirmText(2)).toBe("Erase these 2 Facts? This cannot be undone.");
    expect(initialEraseState.found).toBeUndefined();
  });
});
