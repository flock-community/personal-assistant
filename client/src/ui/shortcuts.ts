/**
 * Keyboard shortcuts of the desktop app. The Chat menu (desktop/src-tauri/src/main.rs) owns ⌘N, ⌘K, ⌘,, ⇧⌘M, ⇧⌘C and ⇧⌘N and
 * sends them to the page as a SHORTCUT_EVENT. The session keys are read here: the menu's ⇧⌘[ does not fire on macOS,
 * which reads the key as "{".
 */
import { createContext, useEffect, useState } from "react";

export const SHORTCUT_EVENT = "pa:shortcut";

export type MenuCommand = "new-chat" | "palette" | "mail" | "calendar" | "notebook" | "settings";

/** The keys of the Inbox run view (ADR 0074): move between open rows, and Archive, Keep or Skip the focused one. */
export const RUN_KEYS = { next: "j", previous: "k", archive: "e", keep: "l", skip: "s" } as const;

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

/** The index [jump] lands on in a list of [count] with [current] on screen; undefined when it leaves the list. */
export function jumpTarget(jump: SessionJump, current: number, count: number): number | undefined {
  const target = jump === "previous" ? current - 1 : jump === "next" ? current + 1 : jump;
  return target >= 0 && target < count ? target : undefined;
}

export interface Command {
  id: string;
  group: string;
  label: string;
  shortcut?: string;
  /** Shown, but not run: as the panel's disabled buttons. */
  disabled?: boolean;
  run: () => void;
}

// shortcut: a substring match per word, not fuzzy; upgrade when the list outgrows a glance.
/** The commands whose label or group holds every word of [query], in their own order. */
export function filterCommands(commands: Command[], query: string): Command[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return commands.filter((command) => {
    const text = `${command.group} ${command.label}`.toLowerCase();
    return words.every((word) => text.includes(word));
  });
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
