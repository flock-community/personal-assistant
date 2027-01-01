import { describe, expect, it, vi } from "vitest";
import { desktopLook, resolveTheme, tellDesktop } from "./theme";

const look = { scheme: "dark" as const, colors: { page: "#1c1c20" } };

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

describe("desktopLook", () => {
  const style = (colorScheme: string, tokens: Record<string, string>) =>
    ({ colorScheme, getPropertyValue: (name: string) => tokens[name] ?? "" }) as unknown as CSSStyleDeclaration;

  it("reads the colours the page has, and leaves out one it has not", () => {
    expect(desktopLook(style("light", { "--color-page": " #f4f5f7", "--color-reactor": "#c99a1e" }))).toEqual({
      scheme: "light",
      colors: { page: "#f4f5f7", reactor: "#c99a1e" },
    });
  });

  it("is dark unless the page is light", () => {
    expect(desktopLook(style("normal", {})).scheme).toBe("dark");
  });
});

describe("tellDesktop", () => {
  it("sends the theme and its colours to the desktop app", () => {
    const invoke = vi.fn(() => Promise.resolve());
    tellDesktop("catppuccin-mocha", look, { __TAURI__: { core: { invoke } } });
    expect(invoke).toHaveBeenCalledWith("set_theme", { theme: "catppuccin-mocha", look });
  });

  it("does nothing outside the desktop app", () => {
    expect(() => tellDesktop("gilded", look, {})).not.toThrow();
  });

  it("ignores a refused call", async () => {
    const invoke = vi.fn(() => Promise.reject(new Error("not allowed")));
    tellDesktop("gilded", look, { __TAURI__: { core: { invoke } } });
    await Promise.resolve();
    expect(invoke).toHaveBeenCalled();
  });
});
