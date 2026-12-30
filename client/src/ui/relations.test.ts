import { describe, expect, it } from "vitest";
import type { ErasableFact, RelationSummary } from "../capture/port";
import {
  cancel,
  eraseConfirmText,
  erasedRelationText,
  factCount,
  failed,
  finished,
  initialRelationsState,
  linkedNames,
  listed,
  open,
  relationProblem,
  unlinkConfirmText,
} from "./relations";

const link = { factId: "f9", statement: "Al is Alice.", relationId: "r2", name: "Al" };
const alice: RelationSummary = { relationId: "r1", name: "Alice", facts: 2, links: [link], addresses: [] };
const bob: RelationSummary = { relationId: "r3", name: "Bob", facts: 0, links: [], addresses: [] };

function fact(factId: string, statement: string): ErasableFact {
  return { factId, statement, provenance: "ASSERTED", validFrom: "2026-09-20T08:00:00Z" };
}

describe("the People list", () => {
  it("counts Facts and names the linked people", () => {
    expect(factCount(0)).toBe("No Facts");
    expect(factCount(1)).toBe("1 Fact");
    expect(factCount(2)).toBe("2 Facts");
    expect(linkedNames(alice)).toBe("Same person as Al");
    expect(linkedNames(bob)).toBeUndefined();
  });

  it("keeps an open action only while its Relation is still listed", () => {
    const erasing = open(listed(initialRelationsState, [alice, bob]), { kind: "erase", relationId: "r1", facts: [] });
    expect(listed(erasing, [alice, bob]).action).toEqual(erasing.action);
    expect(listed(erasing, [bob]).action).toBeUndefined();
  });

  it("clears what the last action said when the next one opens, and closes the action when it is done", () => {
    const done = finished(open(initialRelationsState, { kind: "unlink", relationId: "r1", link }), "Alice and Al are two people again.");
    expect(done).toEqual({ done: "Alice and Al are two people again." });
    const renaming = open(failed(done, "x"), { kind: "rename", relationId: "r1", draft: "Alice" });
    expect(renaming.done).toBeUndefined();
    expect(renaming.problem).toBeUndefined();
    expect(cancel(renaming).action).toBeUndefined();
  });
});

describe("the confirmations", () => {
  it("lists what erasing a person destroys and what stays", () => {
    expect(eraseConfirmText("Alice", [fact("f1", "Alice lives in Lisbon."), fact("f9", "Al is Alice.")])).toBe(
      "Erase Alice and these 2 Facts? This cannot be undone. What you said about yourself that mentions Alice stays.",
    );
    expect(eraseConfirmText("Bob", [])).toBe("Erase Bob? This cannot be undone. What you said about yourself that mentions Bob stays.");
    expect(eraseConfirmText("Bob", [], ["bob@example.com", "b@work.nl"])).toBe(
      "Erase Bob and the mail addresses bob@example.com, b@work.nl? This cannot be undone. What you said about yourself that mentions Bob stays.",
    );
    expect(erasedRelationText("Alice", 1)).toBe("Erased Alice and 1 fact. Alice is gone from Recall, the Audit and the Notebook.");
  });

  it("says that undoing a link keeps both names", () => {
    expect(unlinkConfirmText("Alice", link)).toContain("Both names stay");
  });

  it("puts the Problem codes in words", () => {
    expect(relationProblem("relation-changed")).toContain("Nothing was erased");
    expect(relationProblem("name-taken", "Al is another Relation. Say that the two names are one person, or erase one")).toBe(
      "Al is another Relation. Say that the two names are one person, or erase one.",
    );
    expect(relationProblem("address-taken", "Al has this address. Remove it there first")).toBe("Al has this address. Remove it there first.");
    expect(relationProblem("invalid-address", "x")).toBe("That is not a mail address the assistant can search for.");
    expect(relationProblem("address-not-held")).toBe("That person does not hold that address. Nothing was removed.");
    expect(relationProblem("other", "described")).toBe("described");
  });
});
