import { describe, expect, it } from "vitest";
import { derivePosture } from "./posture";

describe("derivePosture", () => {
  it("is WAITING when the session is empty and the composer is unfocused", () => {
    expect(derivePosture(false, false)).toBe("WAITING");
  });

  it("is ATTENDING when the composer is focused, regardless of session content", () => {
    expect(derivePosture(false, true)).toBe("ATTENDING");
  });

  it("is ATTENDING once the session has utterances, regardless of focus", () => {
    expect(derivePosture(true, false)).toBe("ATTENDING");
    expect(derivePosture(true, true)).toBe("ATTENDING");
  });

  it("takes exactly the two layout booleans DESIGN.md names — no third parameter for content or latency", () => {
    expect(derivePosture.length).toBe(2);
  });
});
