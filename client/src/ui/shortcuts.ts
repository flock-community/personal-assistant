/**
 * Keyboard shortcuts. In the desktop app the Chat menu (desktop/src-tauri/src/main.rs) owns ⌘N, ⌘K, ⌘,, ⇧⌘M, ⇧⌘C and ⇧⌘N
 * and sends them to the page as a SHORTCUT_EVENT; in a browser and the Android app the page reads the same keys itself
 * (menuShortcut). ⇧⌘T (Tasks) and the session keys are read here everywhere: the menu has no Tasks item, and its ⇧⌘[
 * does not fire on macOS, which reads the key as "{".
 */
import { createContext, useEffect, useState, useSyncExternalStore } from "react";

export const SHORTCUT_EVENT = "pa:shortcut";

export type MenuCommand = "new-chat" | "palette" | "mail" | "calendar" | "notebook" | "settings" | "tasks";

/** The keys of the Inbox run view (ADR 0074): move between open rows, and Archive, Keep or Skip the focused one. */
export const RUN_KEYS = { next: "j", previous: "k", archive: "e", keep: "l", skip: "s", undo: "u" } as const;

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.userAgent);

/** What the user sees for Mod (+Shift) + key: "⇧⌘M" on macOS, "Ctrl+Shift+M" elsewhere. */
export function keysLabel(key: string, shift = false, mac = isMac): string {
  return mac ? `${shift ? "⇧" : ""}⌘${key}` : `Ctrl+${shift ? "Shift+" : ""}${key}`;
}

/** The same keys as aria-keyshortcuts. */
export function ariaKeys(key: string, shift = false, mac = isMac): string {
  return `${mac ? "Meta" : "Control"}+${shift ? "Shift+" : ""}${key}`;
}

/** An index into the Sessions list for Mod+1…9, or a step for Mod+Shift+[ and Mod+Shift+]. */
export type SessionJump = number | "previous" | "next";

type Keys = Pick<KeyboardEvent, "code" | "metaKey" | "ctrlKey" | "shiftKey" | "altKey">;

export function sessionJump(event: Keys, mac = isMac): SessionJump | undefined {
  const mod = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!mod || event.altKey) return undefined;
  if (event.shiftKey) return event.code === "BracketLeft" ? "previous" : event.code === "BracketRight" ? "next" : undefined;
  const digit = /^Digit([1-9])$/.exec(event.code);
  return digit ? Number(digit[1]) - 1 : undefined;
}

/** The Chat menu's keys (and ⇧⌘T, which only the page reads), by physical key so a keyboard layout does not move them. */
const MENU_KEYS: Record<string, MenuCommand> = {
  KeyN: "new-chat",
  KeyK: "palette",
  Comma: "settings",
  "Shift+KeyM": "mail",
  "Shift+KeyC": "calendar",
  "Shift+KeyN": "notebook",
  "Shift+KeyT": "tasks",
};

/** The menu command of Mod (+Shift) + key, as the desktop menu maps it. */
export function menuShortcut(event: Keys, mac = isMac): MenuCommand | undefined {
  const mod = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (!mod || event.altKey) return undefined;
  return MENU_KEYS[`${event.shiftKey ? "Shift+" : ""}${event.code}`];
}

/** The index [jump] lands on in a list of [count] with [current] on screen; undefined when it leaves the list. */
export function jumpTarget(jump: SessionJump, current: number, count: number): number | undefined {
  const target = jump === "previous" ? current - 1 : jump === "next" ? current + 1 : jump;
  return target >= 0 && target < count ? target : undefined;
}

/** Whether this is the desktop app, whose window main.rs marks once the page has loaded. */
export function isDesktop(): boolean {
  return "desktop" in document.documentElement.dataset;
}

function onDesktopMark(changed: () => void) {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributeFilter: ["data-desktop"] });
  return () => observer.disconnect();
}

/**
 * True in the desktop app. Only there do the Mod shortcuts other than ⌘K reach the page: Chrome and Edge keep ⌘N, ⇧⌘N,
 * ⇧⌘T, ⇧⌘C, ⇧⌘M and ⌘1…9 for themselves, so the browser shows the G sequences instead.
 */
export function useDesktop(): boolean {
  return useSyncExternalStore(onDesktopMark, isDesktop, () => typeof document !== "undefined" && isDesktop());
}

/** The views a G sequence opens: G, then the letter. */
export const GO_KEYS = {
  mail: "M",
  tasks: "T",
  calendar: "C",
  scheduled: "R",
  decisions: "D",
  agents: "H",
  notebook: "N",
  settings: "S",
  features: "F",
  audit: "A",
  privacy: "P",
} as const;
export type GoView = keyof typeof GO_KEYS;

/** How long after G its letter still counts. */
export const SEQUENCE_MS = 1500;

export function goLabel(view: GoView): string {
  return `G ${GO_KEYS[view]}`;
}

/** Whether a key pressed in [target] is text the user types, which no single-key shortcut may take. */
export function typingIn(target: EventTarget | null): boolean {
  const element = target as { tagName?: string; isContentEditable?: boolean } | null;
  return !!element && (/^(INPUT|TEXTAREA|SELECT)$/.test(element.tagName ?? "") || element.isContentEditable === true);
}

/**
 * What a key without Mod or Alt does outside a text field: "g" starts a sequence, the letter after it ([afterG]) names
 * a view, and "/" goes to the composer. Anything else is undefined, which also ends a sequence.
 */
export function keySequence(
  event: Pick<KeyboardEvent, "key" | "metaKey" | "ctrlKey" | "altKey">,
  afterG: boolean,
): GoView | "g" | "composer" | undefined {
  if (event.metaKey || event.ctrlKey || event.altKey) return undefined;
  const key = event.key.toUpperCase();
  if (afterG) {
    const view = (Object.keys(GO_KEYS) as GoView[]).find((name) => GO_KEYS[name] === key);
    if (view) return view;
  }
  if (key === "G") return "g";
  return event.key === "/" ? "composer" : undefined;
}

export interface Command {
  id: string;
  group: string;
  label: string;
  shortcut?: string;
  /** Shown, but not run: as the panel's disabled buttons. */
  disabled?: boolean;
  /** The mode, theme or model in use: listed as it is, marked Current, and not run. */
  current?: boolean;
  /** Matched by a search as the label is, but not shown: the "Mode: Sparring" of a Mode row labelled "Sparring". */
  keywords?: string;
  /** Listed only once the user types: the Session already on screen. */
  searchOnly?: boolean;
  run: () => void;
}

// shortcut: a substring match per word, not fuzzy; upgrade when the list outgrows a glance.
/**
 * The commands whose label, group or keywords hold every word of [query]: those whose label starts with the query first,
 * then the rest, each in their own order, and then each group's together at the place of its first. An empty query lists
 * all but the search-only ones.
 */
export function filterCommands(commands: Command[], query: string): Command[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const matches = commands.filter((command) => {
    if (words.length === 0) return !command.searchOnly;
    const text = `${command.group} ${command.label} ${command.keywords ?? ""}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
  const prefix = words.join(" ");
  if (!prefix) return matches;
  const starts = (command: Command) => command.label.toLowerCase().startsWith(prefix);
  const ranked = [...matches.filter(starts), ...matches.filter((command) => !starts(command))];
  // Each group once, at the rank of its first match: the palette shows one heading per group.
  const order = [...new Set(ranked.map((command) => command.group))];
  return order.flatMap((group) => ranked.filter((command) => command.group === group));
}

/** Whether the palette runs [command]: a disabled row and the one in use are listed, but not run. */
export function runnable(command: Command | undefined): boolean {
  return !!command && !command.disabled && !command.current;
}

/**
 * The index of the first runnable command [by] steps on from [from], wrapping round the list when [wrap], or -1 when
 * there is none. From -1 forward it is the first runnable one; from the length backward, the last.
 */
export function nextRunnable(commands: Command[], from: number, by: 1 | -1, wrap = true): number {
  const count = commands.length;
  for (let step = 1; step <= count; step++) {
    const index = wrap ? (((from + by * step) % count) + count) % count : from + by * step;
    if (index < 0 || index >= count) return -1;
    if (runnable(commands[index])) return index;
  }
  return -1;
}

/** Whether the hints of useModifierHints are shown. */
export const ShortcutHints = createContext(false);

const HINT_DELAY_MS = 200;
const MOD_KEY = isMac ? "Meta" : "Control";

/**
 * True while the user holds Mod alone for HINT_DELAY_MS in the desktop app, as T3 Code does. Any other key, the
 * release, or the window losing focus hides the hints; blur also covers a keyup that never arrives.
 */
export function useModifierHints(): boolean {
  const [shown, setShown] = useState(false);
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const hide = () => {
      clearTimeout(timer);
      timer = undefined;
      setShown(false);
    };
    const onDown = (event: KeyboardEvent) => {
      if (event.key !== MOD_KEY || event.shiftKey || event.altKey || !("desktop" in document.documentElement.dataset)) {
        hide();
        return;
      }
      if (timer === undefined) timer = setTimeout(() => setShown(true), HINT_DELAY_MS);
    };
    const onUp = (event: KeyboardEvent) => {
      if (event.key === MOD_KEY) hide();
    };
    window.addEventListener("keydown", onDown);
    window.addEventListener("keyup", onUp);
    window.addEventListener("blur", hide);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("keydown", onDown);
      window.removeEventListener("keyup", onUp);
      window.removeEventListener("blur", hide);
    };
  }, []);
  return shown;
}
