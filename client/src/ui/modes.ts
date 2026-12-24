/**
 * The Modes (ADR 0042, ADR 0043): how the assistant answers a Message. The user manages them on the settings page, so
 * the client works from the catalog the backend sends, cached for the next start and for offline use. Every Message
 * from the user carries the id of the Mode it was sent in, and a Session's Mode is the Mode of its last Message from
 * the user. A switch the user makes before writing is held here, per Session, until the next Message carries it. Pure,
 * like messages.ts, so it is testable without a DOM.
 */

import type { Mode, ModeCatalog, ModeInfo } from "../capture/port";

const builtIn = (id: string, name: string, symbol: string, description: string, command: string, on = true): ModeInfo => ({
  id,
  name,
  symbol,
  description,
  command,
  prompt: "",
  retired: !on,
});

/** The catalog before the backend has sent one: the built-in Modes, without their prompts, Sparring and Braindump on. */
export const BUILT_IN_CATALOG: ModeCatalog = {
  modes: [
    builtIn("SPARRING", "Sparring", "›", "Questions and pushes back", "spar"),
    builtIn("BRAINDUMP", "Braindump", "≡", "Lists your thoughts back, adds nothing", "dump"),
    builtIn("ANSWER", "Answer", "?", "Answers directly, no pushback", "answer", false),
    builtIn("PLAN", "Plan", "→", "Turns a goal into steps", "plan", false),
    builtIn("DECIDE", "Decide", "⇆", "Weighs options, you pick one", "decide", false),
    builtIn("REFLECT", "Reflect", "~", "Listens and mirrors back", "reflect", false),
  ],
  sessionDefault: "SPARRING",
  voiceNoteDefault: "BRAINDUMP",
};

/** Composer commands that are not a Mode's. */
export const RESERVED_COMMANDS = ["erase"];

/** The Modes the menu offers, in order: every Mode not retired. */
export function menuModes(catalog: ModeCatalog): ModeInfo[] {
  return catalog.modes.filter((mode) => !mode.retired);
}

/** The Mode for a new Session. */
export function defaultMode(catalog: ModeCatalog): ModeInfo {
  return usable(catalog, catalog.sessionDefault) ?? menuModes(catalog)[0] ?? BUILT_IN_CATALOG.modes[0]!;
}

function usable(catalog: ModeCatalog, id: Mode | undefined): ModeInfo | undefined {
  return catalog.modes.find((mode) => mode.id === id && !mode.retired);
}

/** The Mode by its id, retired or not, for a label; one the catalog does not know reads as its id. */
export function modeInfo(catalog: ModeCatalog, id: Mode): ModeInfo {
  return catalog.modes.find((mode) => mode.id === id) ?? { ...builtIn(id, id, "·", "", ""), retired: true };
}

const COMMAND = /^\/([a-z]+)$/i;

/**
 * The Mode a composer line switches to when the whole line is the command of a Mode in the menu, such as "/plan";
 * undefined for any other line. Such a line is never captured: it carries no words of the user's.
 */
export function modeCommand(text: string, catalog: ModeCatalog): Mode | undefined {
  const word = COMMAND.exec(text.trim())?.[1]?.toLowerCase();
  return word === undefined ? undefined : menuModes(catalog).find((mode) => mode.command === word)?.id;
}

interface Said {
  role: "user" | "assistant";
  mode?: Mode;
}

/**
 * The Mode the Session is in: that of its last Message from the user, unless that Mode is retired or unknown; else
 * the default for a new Session.
 */
export function sessionMode(messages: readonly Said[], catalog: ModeCatalog): Mode {
  for (let index = messages.length - 1; index >= 0; index -= 1) {
    const message = messages[index]!;
    if (message.role === "user") return usable(catalog, message.mode)?.id ?? defaultMode(catalog).id;
  }
  return defaultMode(catalog).id;
}

/** The Mode the composer sends in: the switch held for the Session while it is in the menu, else the Session's own. */
export function composerMode(held: Mode | undefined, messages: readonly Said[], catalog: ModeCatalog): Mode {
  return usable(catalog, held)?.id ?? sessionMode(messages, catalog);
}

/**
 * The ids of the Messages from the user whose Mode differs from the one before, the first compared with the default
 * for a new Session. The transcript names the Mode only there, so it shows where the Mode switched without labelling
 * every Message.
 */
export function modeChanges<T extends Said & { messageId: string }>(
  messages: readonly T[],
  catalog: ModeCatalog,
): Set<string> {
  const changed = new Set<string>();
  let previous: Mode = defaultMode(catalog).id;
  for (const message of messages) {
    if (message.role !== "user") continue;
    const mode = message.mode ?? previous;
    if (mode !== previous) changed.add(message.messageId);
    previous = mode;
  }
  return changed;
}

const CATALOG_KEY = "pa.modes";

/** The catalog the backend sent last, so the menu is right at the next start and offline; else the built-in one. */
export function loadCachedCatalog(storage: Pick<Storage, "getItem"> | undefined = safeStorage()): ModeCatalog {
  try {
    const raw = storage?.getItem(CATALOG_KEY);
    if (!raw) return BUILT_IN_CATALOG;
    const parsed = JSON.parse(raw) as Partial<ModeCatalog>;
    if (!Array.isArray(parsed.modes) || typeof parsed.sessionDefault !== "string") return BUILT_IN_CATALOG;
    const modes = parsed.modes.filter(
      (mode): mode is ModeInfo =>
        typeof mode?.id === "string" && typeof mode.name === "string" && typeof mode.symbol === "string",
    );
    if (modes.length === 0) return BUILT_IN_CATALOG;
    return {
      modes,
      sessionDefault: parsed.sessionDefault,
      voiceNoteDefault: typeof parsed.voiceNoteDefault === "string" ? parsed.voiceNoteDefault : "BRAINDUMP",
    };
  } catch {
    return BUILT_IN_CATALOG;
  }
}

export function saveCachedCatalog(catalog: ModeCatalog, storage: Pick<Storage, "setItem"> | undefined = safeStorage()) {
  try {
    storage?.setItem(CATALOG_KEY, JSON.stringify(catalog));
  } catch {
    // A private window or blocked storage: the next start shows the built-in Modes until the backend answers.
  }
}

const HELD_KEY = "pa.held-modes";

/** The switches held per Session; empty when storage is unavailable, so the composer falls back to the Session's Mode. */
export function loadHeldModes(storage: Pick<Storage, "getItem"> | undefined = safeStorage()): Record<string, Mode> {
  try {
    const raw = storage?.getItem(HELD_KEY);
    if (!raw) return {};
    const parsed: unknown = JSON.parse(raw);
    if (typeof parsed !== "object" || parsed === null) return {};
    return Object.fromEntries(
      Object.entries(parsed).filter((entry): entry is [string, Mode] => typeof entry[1] === "string"),
    );
  } catch {
    return {};
  }
}

export function saveHeldModes(held: Record<string, Mode>, storage: Pick<Storage, "setItem"> | undefined = safeStorage()): void {
  try {
    storage?.setItem(HELD_KEY, JSON.stringify(held));
  } catch {
    // A private window or blocked storage: the switch then lasts until the page reloads.
  }
}

function safeStorage(): Storage | undefined {
  try {
    return typeof localStorage === "undefined" ? undefined : localStorage;
  } catch {
    return undefined;
  }
}

/**
 * Where the Session on screen is held: its id, and the client group it was captured under before the backend minted
 * the id. A switch made before a first Message is drained is held under the group, and must survive the id arriving.
 */
export interface HoldKeys {
  sessionId?: string;
  clientGroupRef: string;
}

function keysOf({ sessionId, clientGroupRef }: HoldKeys): string[] {
  const group = `group:${clientGroupRef}`;
  return sessionId ? [sessionId, group] : [group];
}

/** The switch held for the Session on screen, if any. */
export function heldMode(held: Record<string, Mode>, keys: HoldKeys): Mode | undefined {
  for (const key of keysOf(keys)) if (key in held) return held[key];
  return undefined;
}

/** The held switches with the one for the Session set; a switch back to the Session's own Mode holds nothing. */
export function hold(held: Record<string, Mode>, keys: HoldKeys, mode: Mode, own: Mode): Record<string, Mode> {
  const rest = release(held, keys);
  return mode === own ? rest : { ...rest, [keysOf(keys)[0]!]: mode };
}

/** The held switches without the Session's: the Message just sent carries it now. */
export function release(held: Record<string, Mode>, keys: HoldKeys): Record<string, Mode> {
  const gone = keysOf(keys).filter((key) => key in held);
  if (gone.length === 0) return held;
  return Object.fromEntries(Object.entries(held).filter(([key]) => !gone.includes(key)));
}

// ---- Editing the catalog on the settings page ----

/** A new Mode the user adds, with an id the backend keeps: lowercase letters, digits and dashes. */
export function newMode(catalog: ModeCatalog, mint: () => string = () => crypto.randomUUID()): ModeInfo {
  let number = catalog.modes.length + 1;
  const names = new Set(catalog.modes.map((mode) => mode.name.toLowerCase()));
  const commands = new Set(catalog.modes.map((mode) => mode.command));
  while (names.has(`mode ${number}`) || commands.has(`mode${spelled(number)}`)) number += 1;
  return {
    id: mint().toLowerCase(),
    name: `Mode ${number}`,
    symbol: "◇",
    description: "",
    command: `mode${spelled(number)}`,
    prompt: "",
    retired: false,
  };
}

/** A number as letters, since a command is letters only: 7 → "g", 27 → "aa". */
function spelled(number: number): string {
  let letters = "";
  for (let n = number; n > 0; n = Math.floor((n - 1) / 26)) letters = String.fromCharCode(97 + ((n - 1) % 26)) + letters;
  return letters;
}

export const MAX_PROMPT_CHARS = 2000;

/** The most characters a prompt may have: what the backend reported fits under the framing cap, else 2000. */
export function promptLimit(catalog: ModeCatalog): number {
  return Math.min(MAX_PROMPT_CHARS, catalog.promptLimit ?? MAX_PROMPT_CHARS);
}

/** The backend counts the room in UTF-16 code units, as `length` does, and the 2000 in characters. */
export function promptFits(prompt: string, limit: number): boolean {
  const trimmed = prompt.trim();
  return trimmed !== "" && [...trimmed].length <= MAX_PROMPT_CHARS && trimmed.length <= limit;
}

/** The Mode as it comes with the assistant; a Mode the user added stays as it is. */
export function resetMode(mode: ModeInfo): ModeInfo {
  return mode.builtIn ? { ...mode, ...mode.builtIn } : mode;
}

/** Whether a built-in Mode differs from what it comes with. */
export function isChanged(mode: ModeInfo): boolean {
  const original = mode.builtIn;
  if (!original) return false;
  return (["name", "symbol", "description", "command", "prompt"] as const).some((key) => mode[key] !== original[key]);
}

/** The catalog with the Mode at `index` moved by `step` places, within bounds. */
export function moveMode(catalog: ModeCatalog, index: number, step: number): ModeCatalog {
  const to = index + step;
  if (to < 0 || to >= catalog.modes.length) return catalog;
  const modes = [...catalog.modes];
  [modes[index], modes[to]] = [modes[to]!, modes[index]!];
  return { ...catalog, modes };
}

/**
 * The catalog with the Mode at `index` in the menu or out of it. The last Mode in the menu stays; a default that leaves
 * it passes to the first Mode still there.
 */
export function switchMode(catalog: ModeCatalog, index: number, on: boolean): ModeCatalog {
  const id = catalog.modes[index]?.id;
  const modes = catalog.modes.map((mode, at) => (at === index ? { ...mode, retired: !on } : mode));
  const first = modes.find((mode) => !mode.retired)?.id;
  if (!first) return catalog;
  const keep = (chosen: Mode) => (!on && chosen === id ? first : chosen);
  return { ...catalog, modes, sessionDefault: keep(catalog.sessionDefault), voiceNoteDefault: keep(catalog.voiceNoteDefault) };
}

/** What the backend's field name points at, for an inline error: { index, field } or the catalog-level field. */
export function refusedField(description: string | undefined): { index?: number; field: string } | undefined {
  if (!description) return undefined;
  const match = /^modes\[(\d+)]\.(\w+)$/.exec(description);
  return match ? { index: Number(match[1]), field: match[2]! } : { field: description };
}
