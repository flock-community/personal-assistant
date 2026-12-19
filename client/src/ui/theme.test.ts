import { describe, expect, it, vi } from "vitest";
import { resolveTheme, tellDesktop } from "./theme";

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

describe("tellDesktop", () => {
  it("sends the theme to the desktop app", () => {
    const invoke = vi.fn(() => Promise.resolve());
    tellDesktop("catppuccin-mocha", { __TAURI__: { core: { invoke } } });
    expect(invoke).toHaveBeenCalledWith("set_theme", { theme: "catppuccin-mocha" });
  });

  it("does nothing outside the desktop app", () => {
    expect(() => tellDesktop("gilded", {})).not.toThrow();
  });

  it("ignores a refused call", async () => {
    const invoke = vi.fn(() => Promise.reject(new Error("not allowed")));
    tellDesktop("gilded", { __TAURI__: { core: { invoke } } });
    await Promise.resolve();
    expect(invoke).toHaveBeenCalled();
  });
});
