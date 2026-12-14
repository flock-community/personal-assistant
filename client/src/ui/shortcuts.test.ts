import { describe, expect, it } from "vitest";
import { filterCommands, jumpTarget, keySequence, keysLabel, menuShortcut, nextRunnable, sessionJump, typingIn, type Command } from "./shortcuts";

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

describe("menuShortcut", () => {
  it("reads the Chat menu's keys and ⇧⌘T, with ⌘ on macOS and Ctrl elsewhere", () => {
    expect(menuShortcut(keys("KeyK", { metaKey: true }), true)).toBe("palette");
    expect(menuShortcut(keys("KeyK", { ctrlKey: true }), false)).toBe("palette");
    expect(menuShortcut(keys("KeyN", { metaKey: true }), true)).toBe("new-chat");
    expect(menuShortcut(keys("KeyN", { metaKey: true, shiftKey: true }), true)).toBe("notebook");
    expect(menuShortcut(keys("KeyM", { metaKey: true, shiftKey: true }), true)).toBe("mail");
    expect(menuShortcut(keys("KeyC", { metaKey: true, shiftKey: true }), true)).toBe("calendar");
    expect(menuShortcut(keys("KeyT", { metaKey: true, shiftKey: true }), true)).toBe("tasks");
    expect(menuShortcut(keys("Comma", { metaKey: true }), true)).toBe("settings");
  });

  it("reads nothing without Mod, with the other modifier, with Alt, or without the Shift the key needs", () => {
    expect(menuShortcut(keys("KeyK"), true)).toBeUndefined();
    expect(menuShortcut(keys("KeyK", { ctrlKey: true }), true)).toBeUndefined();
    expect(menuShortcut(keys("KeyK", { metaKey: true, altKey: true }), true)).toBeUndefined();
    expect(menuShortcut(keys("KeyM", { metaKey: true }), true)).toBeUndefined();
    expect(menuShortcut(keys("KeyC", { metaKey: true }), true)).toBeUndefined();
    expect(menuShortcut(keys("KeyT", { metaKey: true }), true)).toBeUndefined();
  });
});

describe("keySequence", () => {
  const key = (k: string, extra: Partial<KeyboardEvent> = {}) => ({ key: k, metaKey: false, ctrlKey: false, altKey: false, ...extra });

  it("reads G, then a letter, as the view of that letter, in either case", () => {
    expect(keySequence(key("g"), false)).toBe("g");
    expect(keySequence(key("m"), true)).toBe("mail");
    expect(keySequence(key("T"), true)).toBe("tasks");
    expect(keySequence(key("p"), true)).toBe("privacy");
    expect(keySequence(key("r"), true)).toBe("scheduled");
  });

  it("reads a letter without the G before it, or an unknown letter after it, as nothing", () => {
    expect(keySequence(key("m"), false)).toBeUndefined();
    expect(keySequence(key("x"), true)).toBeUndefined();
    expect(keySequence(key("g"), true)).toBe("g");
  });

  it("reads / as the composer, and nothing with Mod or Alt held", () => {
    expect(keySequence(key("/"), false)).toBe("composer");
    expect(keySequence(key("g", { metaKey: true }), false)).toBeUndefined();
    expect(keySequence(key("m", { ctrlKey: true }), true)).toBeUndefined();
    expect(keySequence(key("/", { altKey: true }), false)).toBeUndefined();
  });

  it("leaves the keys typed in a text field alone", () => {
    expect(typingIn({ tagName: "TEXTAREA" } as unknown as EventTarget)).toBe(true);
    expect(typingIn({ tagName: "INPUT" } as unknown as EventTarget)).toBe(true);
    expect(typingIn({ tagName: "DIV", isContentEditable: true } as unknown as EventTarget)).toBe(true);
    expect(typingIn({ tagName: "BUTTON", isContentEditable: false } as unknown as EventTarget)).toBe(false);
    expect(typingIn(null)).toBe(false);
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

  it("matches the keywords too, and lists a search-only command only once the user types", () => {
    const sparring: Command = { ...command("Mode", "Sparring"), keywords: "Mode: Sparring" };
    const here: Command = { ...command("Sessions", "Plan the garden"), searchOnly: true };
    expect(filterCommands([sparring, here], "")).toEqual([sparring]);
    expect(filterCommands([sparring, here], "mode: spar")).toEqual([sparring]);
    expect(filterCommands([sparring, here], "garden")).toEqual([here]);
  });

  it("lists the labels that start with the query first, then the other matches in order", () => {
    const list = [command("Views", "Calendar"), command("Chat", "Close session"), command("Chat", "New session")];
    expect(filterCommands(list, "se").map((c) => c.label)).toEqual(["Close session", "New session"]);
    expect(filterCommands(list, "Ne").map((c) => c.label)).toEqual(["New session"]);
    expect(filterCommands(list, "c").map((c) => c.label)).toEqual(["Calendar", "Close session", "New session"]);
    expect(filterCommands([command("Mode", "Mode: Mail"), command("Views", "Mail")], "mail").map((c) => c.label)).toEqual([
      "Mail",
      "Mode: Mail",
    ]);
  });

  it("lists each group once, the groups in the order of their first match", () => {
    const groups = (list: Command[], query: string) => filterCommands(list, query).map((c) => `${c.group}/${c.label}`);
    const mo = [command("Views", "Models"), command("Mode", "Mode: Sparring"), command("Views", "Memory")];
    expect(groups(mo, "mo")).toEqual(["Views/Models", "Views/Memory", "Mode/Mode: Sparring"]);
    const t = [command("Views", "Tasks"), command("Theme", "Gilded"), command("Theme", "Theme: Jarvis"), command("Views", "Settings")];
    expect(groups(t, "t")).toEqual(["Views/Tasks", "Views/Settings", "Theme/Theme: Jarvis", "Theme/Gilded"]);
  });
});

describe("nextRunnable", () => {
  const row = (label: string, extra: Partial<Command> = {}): Command => ({ id: label, group: "G", label, run: () => undefined, ...extra });
  const rows = [row("Jarvis", { current: true }), row("Mail"), row("Off", { disabled: true }), row("Tasks"), row("Gilded", { current: false, disabled: true })];

  it("finds the first and last runnable rows for Home and End, past the current and disabled ones", () => {
    expect(nextRunnable(rows, -1, 1, false)).toBe(1);
    expect(nextRunnable(rows, rows.length, -1, false)).toBe(3);
  });

  it("steps over disabled and current rows, wrapping round", () => {
    expect(nextRunnable(rows, 1, 1)).toBe(3);
    expect(nextRunnable(rows, 3, 1)).toBe(1);
    expect(nextRunnable(rows, 1, -1)).toBe(3);
  });

  it("is -1 when nothing can run, or the list is empty", () => {
    expect(nextRunnable([row("Jarvis", { current: true })], -1, 1, false)).toBe(-1);
    expect(nextRunnable([row("Jarvis", { current: true })], 0, 1)).toBe(-1);
    expect(nextRunnable([], -1, 1)).toBe(-1);
  });
});

it("words the keys for the platform", () => {
  expect(keysLabel("M", true, true)).toBe("⇧⌘M");
  expect(keysLabel("K", false, false)).toBe("Ctrl+K");
  expect(keysLabel("N", true, false)).toBe("Ctrl+Shift+N");
});
