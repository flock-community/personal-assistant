import { afterEach, describe, expect, it, vi } from "vitest";
import { motionToken } from "./motion";

function stubTokens(tokens: Record<string, string>) {
  vi.stubGlobal("document", { documentElement: {} });
  vi.stubGlobal("getComputedStyle", () => ({ getPropertyValue: (name: string) => tokens[name] ?? "" }));
}

describe("motionToken", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("reads durations in ms or s as milliseconds and easings as strings", () => {
    stubTokens({ "--dur-slow": " 280ms", "--dur-boot": "0.6s", "--ease-out": " cubic-bezier(0.2, 0.7, 0.3, 1)" });
    expect(motionToken("--dur-slow")).toBe(280);
    expect(motionToken("--dur-boot")).toBe(600);
    expect(motionToken("--ease-out")).toBe("cubic-bezier(0.2, 0.7, 0.3, 1)");
  });

  it("falls back when a token is missing", () => {
    stubTokens({});
    expect(motionToken("--dur-missing")).toBe(200);
    expect(motionToken("--ease-missing")).toBe("cubic-bezier(0.2, 0.7, 0.3, 1)");
  });
});
