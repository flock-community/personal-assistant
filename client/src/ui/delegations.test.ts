import { describe, expect, it } from "vitest";
import type { Delegation, DelegationState } from "../capture/port";
import { ended, folderName, handOver } from "./delegations";

const at = (id: string, state: DelegationState): Delegation => ({ id, state, brief: "x", createdAt: "2026-09-25T08:00:00Z" });

describe("delegations", () => {
  it("finds what ended since the last read, and not what had ended before it", () => {
    const before = [at("a", "WORKING"), at("b", "WAITING"), at("c", "FINISHED")];
    const after = [at("a", "FINISHED"), at("b", "WORKING"), at("c", "FINISHED"), at("d", "FAILED")];
    expect(ended(before, after).map(({ id }) => id)).toEqual(["a"]);
  });

  it("reads the brief of a hand-over, and nothing when the arguments hold anything the card would not show", () => {
    const work = { agent: "pi", folder: "/code/app", brief: "One\nTwo" };
    expect(handOver(JSON.stringify(work))).toEqual(work);
    expect(handOver(JSON.stringify({ ...work, draft: "x" }))).toBeUndefined();
    expect(handOver(JSON.stringify({ ...work, brief: 1 }))).toBeUndefined();
    expect(handOver("not json")).toBeUndefined();
  });

  it("names a folder by its last part", () => {
    expect(folderName("/code/app/")).toBe("app");
  });
});
