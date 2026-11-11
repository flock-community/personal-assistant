import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { apiPrefixes } from "./api-prefixes.ts";

const contract = readFileSync(new URL("../../contract/session.ws", import.meta.url), "utf8");
const contractPrefixes = new Set(
  [...contract.matchAll(/^endpoint\s+\w+\s+\w+[^/\n]*\s(\/[a-z-]+)/gm)].map((match) => match[1]),
);

describe("apiPrefixes", () => {
  it("lists the first path segment of every endpoint in the contract", () => {
    expect(contractPrefixes.size).toBeGreaterThan(0);
    expect([...apiPrefixes].sort()).toEqual([...contractPrefixes].sort());
  });
});
