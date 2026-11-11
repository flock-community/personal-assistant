import { describe, expect, it } from "vitest";
import { filterCommands, jumpTarget, keysLabel, sessionJump, type Command } from "./shortcuts";

const keys = (code: string, extra: Partial<KeyboardEvent> = {}) => ({
  code,
  metaKey: false,
  ctrlKey: false,
  shiftKey: false,
  altKey: false,
  ...extra,
});

describe("sessionJump", () => {
  it("reads Mod+1…9 as an index, with ⌘ on macOS and Ctrl elsewhere", () => {
    expect(sessionJump(keys("Digit1", { metaKey: true }), true)).toBe(0);
    expect(sessionJump(keys("Digit9", { ctrlKey: true }), false)).toBe(8);
    expect(sessionJump(keys("Digit1", { ctrlKey: true }), true)).toBeUndefined();
    expect(sessionJump(keys("Digit0", { metaKey: true }), true)).toBeUndefined();
  });

  it("reads Mod+Shift+[ and ] by physical key, as the shifted key is a brace", () => {
    expect(sessionJump(keys("BracketLeft", { metaKey: true, shiftKey: true }), true)).toBe("previous");
    expect(sessionJump(keys("BracketRight", { metaKey: true, shiftKey: true }), true)).toBe("next");
    expect(sessionJump(keys("BracketLeft", { metaKey: true }), true)).toBeUndefined();
    expect(sessionJump(keys("Digit1", { metaKey: true, shiftKey: true }), true)).toBeUndefined();
    expect(sessionJump(keys("Digit1", { metaKey: true, altKey: true }), true)).toBeUndefined();
  });
});

describe("jumpTarget", () => {
  it("steps from the current Session and stays inside the list", () => {
    expect(jumpTarget("next", 0, 3)).toBe(1);
    expect(jumpTarget("previous", 0, 3)).toBeUndefined();
    expect(jumpTarget("next", 2, 3)).toBeUndefined();
    expect(jumpTarget(1, 0, 3)).toBe(1);
    expect(jumpTarget(5, 0, 3)).toBeUndefined();
  });
});

describe("filterCommands", () => {
  const command = (group: string, label: string): Command => ({ id: label, group, label, run: () => undefined });
  const commands = [command("Chat", "New session"), command("Views", "Mail"), command("Views", "Notebook")];

  it("keeps every command for an empty query, in order", () => {
    expect(filterCommands(commands, "  ")).toEqual(commands);
  });

  it("matches every word against the group and label, ignoring case", () => {
    expect(filterCommands(commands, "views NOTE").map((c) => c.label)).toEqual(["Notebook"]);
    expect(filterCommands(commands, "ses")).toHaveLength(1);
    expect(filterCommands(commands, "mail chat")).toEqual([]);
  });
});

it("words the keys for the platform", () => {
  expect(keysLabel("M", true, true)).toBe("⇧⌘M");
  expect(keysLabel("K", false, false)).toBe("Ctrl+K");
  expect(keysLabel("N", true, false)).toBe("Ctrl+Shift+N");
});
