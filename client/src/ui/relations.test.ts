import { describe, expect, it } from "vitest";
import type { RelationSummary } from "../capture/port";
import { afterEraseRelation, afterRename, afterUnlink, confirmEraseRelation, confirmUnlink } from "./relations";

const alice: RelationSummary = { relationId: "r1", name: "Alice", facts: 0, links: [{ factId: "l1", name: "Alise" }] };
const alise: RelationSummary = { relationId: "r2", name: "Alise", facts: 2, links: [{ factId: "l1", name: "Alice" }] };
const bob: RelationSummary = { relationId: "r3", name: "Bob", facts: 1, links: [] };

describe("the Relations list", () => {
  it("drops an erased Relation and every link that named it", () => {
    expect(afterEraseRelation([alice, alise, bob], "r2")).toEqual([{ ...alice, links: [] }, bob]);
  });

  it("drops an undone link from both names", () => {
    expect(afterUnlink([alice, alise, bob], "l1")).toEqual([{ ...alice, links: [] }, { ...alise, links: [] }, bob]);
  });

  it("shows a new name on the Relation and its links, sorted by name", () => {
    expect(afterRename([alice, alise, bob], "r2", "Elise")).toEqual([
      { ...alice, links: [{ factId: "l1", name: "Elise" }] },
      bob,
      { ...alise, name: "Elise" },
    ]);
  });
});

describe("the confirmations", () => {
  it("say what an erase destroys and what stays", () => {
    expect(confirmEraseRelation(alise)).toBe(
      "Erase Alise? This destroys 2 Facts about Alise and its link. What you said about yourself that mentions Alise stays. This cannot be undone.",
    );
    expect(confirmEraseRelation(bob)).toBe(
      "Erase Bob? This destroys 1 Fact about Bob. What you said about yourself that mentions Bob stays. This cannot be undone.",
    );
    expect(confirmUnlink("Alise", "Alice")).toContain("the Facts about each name stay");
  });
});
