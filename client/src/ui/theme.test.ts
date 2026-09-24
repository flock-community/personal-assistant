import { describe, expect, it } from "vitest";
import { resolveTheme } from "./theme";

describe("resolveTheme", () => {
  it("is Mykonos when nothing is stored, as on the first open", () => {
    expect(resolveTheme(null)).toBe("mykonos");
  });

  it("keeps each known theme", () => {
    expect(resolveTheme("mykonos")).toBe("mykonos");
    expect(resolveTheme("terminal-mocha")).toBe("terminal-mocha");
    expect(resolveTheme("terminal-latte")).toBe("terminal-latte");
  });

  it("is Mykonos for an unknown value, such as a theme a later build removed", () => {
    expect(resolveTheme("whitewash")).toBe("mykonos");
    expect(resolveTheme("")).toBe("mykonos");
  });
});
