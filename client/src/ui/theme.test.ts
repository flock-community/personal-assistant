import { describe, expect, it } from "vitest";
import { resolveTheme } from "./theme";

describe("resolveTheme", () => {
  it("is Jarvis when nothing is stored, as on the first open", () => {
    expect(resolveTheme(null)).toBe("jarvis");
  });

  it("keeps each known theme", () => {
    expect(resolveTheme("jarvis")).toBe("jarvis");
    expect(resolveTheme("gilded")).toBe("gilded");
    expect(resolveTheme("catppuccin-mocha")).toBe("catppuccin-mocha");
  });

  it("is Jarvis for an unknown value, such as a theme an earlier build stored", () => {
    expect(resolveTheme("mykonos")).toBe("jarvis");
    expect(resolveTheme("friday")).toBe("jarvis");
    expect(resolveTheme("terminal-mocha")).toBe("jarvis");
    expect(resolveTheme("")).toBe("jarvis");
  });
});
