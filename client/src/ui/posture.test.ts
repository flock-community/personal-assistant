import { describe, expect, it } from "vitest";
import { derivePosture } from "./posture";

describe("derivePosture", () => {
  it("is WAITING when the session is empty and the composer is blank — the cold open", () => {
    expect(derivePosture(false, false)).toBe("WAITING");
  });

  it("is ATTENDING once the composer has text, even with an empty session", () => {
    expect(derivePosture(false, true)).toBe("ATTENDING");
  });

  it("is ATTENDING once the session has utterances, even with a blank composer", () => {
    expect(derivePosture(true, false)).toBe("ATTENDING");
  });

  it("is ATTENDING when both are true", () => {
    expect(derivePosture(true, true)).toBe("ATTENDING");
  });

  it("takes exactly the two layout booleans DESIGN.md names — no third parameter for content or latency", () => {
    expect(derivePosture.length).toBe(2);
  });
});
