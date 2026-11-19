/**
 * The bridge of the Android app (ADR 0044), which shows this client in its Assistant view and puts
 * `window.PersonalAssistantAndroid` on pages of the assistant's origin. Absent in a browser and in the desktop app.
 *
 * The two sides post JSON messages (android-bridge/README.md). The app and the client are built and installed apart,
 * so either can be the older one: the app says which calls it understands, and the client makes no other.
 */

/** The name of the bridge on window. android-bridge/contract.json holds it, and the app's tests check it. */
export const ANDROID_GLOBAL = "PersonalAssistantAndroid";

/** The version of the bridge this client was written for. An app that says a lower one is asked to be updated. */
export const BRIDGE_VERSION = 2;

/** Every call of the bridge, for the contract tests. */
export const ANDROID_CALLS = [
  "checkSpeechPack",
  "dismissVoiceNotes",
  "downloadSpeechPack",
  "hello",
  "openVoiceNotes",
  "recordVoiceNote",
  "reload",
  "setAddress",
  "setAssistantName",
  "setLanguage",
  "setLook",
  "setTranscription",
  "takeShared",
] as const;
export type AndroidCall = (typeof ANDROID_CALLS)[number];

/**
 * The calls every app with the message bridge understands: those of version 2. A call added later is left out of
 * this list, so the client makes it only once the app's hello has listed it.
 */
const SINCE_VERSION_2: readonly AndroidCall[] = ANDROID_CALLS;

/** The colours of the client's look that the app draws its Voice notes view with: the `--color-*` tokens of app.css. */
export const LOOK_COLORS = [
  "page",
  "panel",
  "chrome",
  "ink",
  "muted",
  "line",
  "line-soft",
  "accent",
  "accent-strong",
  "on-accent",
  "core",
  "glow",
  "frame",
  "reactor",
  "light",
  "reactor-caption",
  "pending",
  "danger",
  "vignette",
] as const;
export type LookColor = (typeof LOOK_COLORS)[number];

/** The client's look. Each colour is `#rrggbbaa`; one the client could not read is left out, and the app keeps its own. */
export interface Look {
  theme: string;
  colors: Partial<Record<LookColor, string>>;
}

/** Where the client draws the cold open's reactor, in CSS pixels of the viewport, so the app draws its own there. */
export interface ReactorPlace {
  top: number;
  size: number;
}

export type Transcription = "laptop" | "phone";
export type SpeechPack = "installed" | "downloading" | "available" | "unsupported" | "no_recogniser";

export interface PhoneSettings {
  address: string | null;
  transcription: Transcription;
  language: string;
  languages: { tag: string; label: string }[];
  /** Null until the phone has checked the pack of the language. */
  speechPack: SpeechPack | null;
  waiting: number;
  refused: number;
  untranscribed: number;
  recording: boolean;
  /** The Sessions the backend stored voice notes in, oldest first, that the client has not shown yet. Absent in an app before 0.1.4. */
  storedIn?: string[];
}

interface CallArgs {
  hello: [];
  /** Starts a voice note in the Voice notes view, as the side button does (ADR 0034). */
  recordVoiceNote: [ReactorPlace | null];
  openVoiceNotes: [ReactorPlace | null];
  setLook: [Look];
  /** The assistant's name (ADR 0035), for the header of the Voice notes view. */
  setAssistantName: [string];
  /** The app asks the user before it moves; an address it does not take comes back as addressRefused. */
  setAddress: [string];
  setTranscription: [Transcription];
  setLanguage: [string];
  checkSpeechPack: [];
  downloadSpeechPack: [];
  /** Loads the client again. */
  reload: [];
  /** The client showed the Sessions of the stored voice notes: the app forgets them. */
  dismissVoiceNotes: [];
  /** The client put the shared text in its composer: the app forgets it. */
  takeShared: [];
}

/** What the client knows of the app. A new object after every change, for useSyncExternalStore. */
export interface AndroidState {
  /** The app's bridge version: 1 for the apps before the message bridge, undefined until the app said hello. */
  version: number | undefined;
  calls: readonly string[];
  /** Undefined until the app said hello. */
  phone: PhoneSettings | undefined;
  /** Why the app did not take the last address, until the next one is sent. */
  addressRefused: string | undefined;
  /** Text another app shared to the Android app, until the client took it into its composer. */
  shared: string | undefined;
}

export interface AndroidApp {
  /** Whether the app understands [call]. Calling one it does not is no error, and does nothing. */
  can(call: AndroidCall): boolean;
  call<C extends AndroidCall>(call: C, ...args: CallArgs[C]): void;
  state(): AndroidState;
  subscribe(listener: () => void): () => void;
}

/** The app is older than this client: some of what the client offers, the app cannot do. */
export function outdated(state: AndroidState): boolean {
  return state.version !== undefined && state.version < BRIDGE_VERSION;
}

/** The object the app's WebView puts on window (androidx.webkit's WebMessageListener). */
interface MessagePort {
  postMessage(message: string): void;
  onmessage: ((event: { data: unknown }) => void) | null;
}

/** The bridge of the apps up to 0.1.3: methods that answer at once, and an event on window. */
interface LegacyBridge {
  recordVoiceNote(): void;
  openVoiceNotes?(): void;
  setTheme?(theme: string): void;
  setAssistantName?(name: string): void;
  phoneSettings?(): string;
  setAddress?(address: string): string;
  setTranscription?(transcription: string): void;
  setLanguage?(tag: string): void;
  checkSpeechPack?(): void;
  downloadSpeechPack?(): void;
}
const LEGACY_CHANGED = "personal-assistant-android";

function store(initial: AndroidState) {
  let state = initial;
  const listeners = new Set<() => void>();
  return {
    get: () => state,
    set(change: Partial<AndroidState>) {
      state = { ...state, ...change };
      for (const listener of [...listeners]) listener();
    },
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
  };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function messageApp(port: MessagePort): AndroidApp {
  const held = store({ version: undefined, calls: SINCE_VERSION_2, phone: undefined, addressRefused: undefined, shared: undefined });
  port.onmessage = (event) => {
    let message: unknown;
    try {
      message = JSON.parse(String(event.data));
    } catch {
      return;
    }
    if (!isRecord(message)) return;
    const change: Partial<AndroidState> = {};
    if (isRecord(message.hello) && typeof message.hello.version === "number" && Array.isArray(message.hello.calls)) {
      change.version = message.hello.version;
      change.calls = message.hello.calls.filter((call): call is string => typeof call === "string");
    }
    if (isRecord(message.phone)) {
      change.phone = message.phone as unknown as PhoneSettings;
      // Shared text comes with the phone's state, and is gone from it once the client took it.
      change.shared = typeof message.shared === "string" ? message.shared : undefined;
    }
    if (typeof message.addressRefused === "string") change.addressRefused = message.addressRefused;
    if (Object.keys(change).length > 0) held.set(change);
  };
  const app: AndroidApp = {
    can: (call) => held.get().calls.includes(call),
    call(call, ...args) {
      if (!app.can(call)) return;
      if (call === "setAddress") held.set({ addressRefused: undefined });
      if (call === "takeShared") held.set({ shared: undefined });
      port.postMessage(JSON.stringify({ call, args }));
    },
    state: held.get,
    subscribe: held.subscribe,
  };
  app.call("hello");
  return app;
}

function legacyApp(bridge: LegacyBridge, host: object): AndroidApp {
  const read = (): PhoneSettings | undefined => {
    try {
      return (JSON.parse(bridge.phoneSettings?.() ?? "null") as PhoneSettings | null) ?? undefined;
    } catch {
      return undefined;
    }
  };
  const does: Partial<{ [C in AndroidCall]: (...args: CallArgs[C]) => void }> = {
    recordVoiceNote: () => bridge.recordVoiceNote(),
    openVoiceNotes: bridge.openVoiceNotes && (() => bridge.openVoiceNotes?.()),
    setLook: bridge.setTheme && ((look) => bridge.setTheme?.(look.theme)),
    setAssistantName: bridge.setAssistantName && ((name) => bridge.setAssistantName?.(name)),
    setAddress: bridge.setAddress && ((address) => held.set({ addressRefused: bridge.setAddress?.(address) || undefined })),
    setTranscription: bridge.setTranscription && ((transcription) => bridge.setTranscription?.(transcription)),
    setLanguage: bridge.setLanguage && ((tag) => bridge.setLanguage?.(tag)),
    checkSpeechPack: bridge.checkSpeechPack && (() => bridge.checkSpeechPack?.()),
    downloadSpeechPack: bridge.downloadSpeechPack && (() => bridge.downloadSpeechPack?.()),
  };
  const calls = ANDROID_CALLS.filter((call) => does[call] !== undefined);
  const held = store({ version: 1, calls, phone: read(), addressRefused: undefined, shared: undefined });
  if ("addEventListener" in host) (host as EventTarget).addEventListener(LEGACY_CHANGED, () => held.set({ phone: read() }));
  return {
    can: (call) => calls.includes(call),
    call(call, ...args) {
      (does[call] as ((...given: unknown[]) => void) | undefined)?.(...args);
    },
    state: held.get,
    subscribe: held.subscribe,
  };
}

// One app per window: the bridge has one place for its listener, and React's StrictMode runs an initialiser twice.
const apps = new WeakMap<object, AndroidApp>();

export function androidApp(host: object = globalThis): AndroidApp | undefined {
  const bridge = (host as Record<string, unknown>)[ANDROID_GLOBAL];
  if (typeof bridge !== "object" || bridge === null) return undefined;
  const made = apps.get(bridge);
  if (made) return made;
  const candidate = bridge as Partial<MessagePort & LegacyBridge>;
  const app =
    typeof candidate.postMessage === "function"
      ? messageApp(candidate as MessagePort)
      : typeof candidate.recordVoiceNote === "function"
        ? legacyApp(candidate as LegacyBridge, host)
        : undefined;
  if (app) apps.set(bridge, app);
  return app;
}

/** The voice notes that wait on the phone for the user: the laptop refused them, or the phone could not transcribe them. */
export function voiceNotesNeedingUser(state: AndroidState | undefined): number {
  return (state?.phone?.refused ?? 0) + (state?.phone?.untranscribed ?? 0);
}

/** The Session of the newest voice note the backend stored and the client has not shown yet. */
export function storedVoiceNoteSession(state: AndroidState | undefined): string | undefined {
  return state?.phone?.storedIn?.at(-1);
}

const NO_APP = () => () => {};
const NO_STATE = () => undefined;

/** What the client knows of the app, for useSyncExternalStore; undefined outside the app. */
export function androidStore(app: AndroidApp | undefined): [(listener: () => void) => () => void, () => AndroidState | undefined] {
  return app ? [app.subscribe, app.state] : [NO_APP, NO_STATE];
}

/** `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa` as `#rrggbbaa`; anything else is undefined. */
export function cssHex(value: string): string | undefined {
  const hex = /^#([0-9a-f]{3,8})$/i.exec(value.trim())?.[1]?.toLowerCase();
  if (!hex) return undefined;
  if (hex.length === 3 || hex.length === 4) {
    const wide = [...hex].map((digit) => digit + digit).join("");
    return `#${wide.length === 6 ? `${wide}ff` : wide}`;
  }
  if (hex.length === 6) return `#${hex}ff`;
  return hex.length === 8 ? `#${hex}` : undefined;
}

/**
 * The look of [theme] as the app draws it. [token] reads a `--color-*` token of app.css as the page computed it: the
 * tokens are written as hex, and a `var()` in one is resolved by then.
 */
export function readLook(theme: string, token: (property: string) => string): Look {
  const colors: Look["colors"] = {};
  for (const name of LOOK_COLORS) {
    const color = cssHex(token(`--color-${name}`));
    if (color) colors[name] = color;
  }
  return { theme, colors };
}

/** The look the page shows now. */
export function pageLook(theme: string): Look {
  const style = getComputedStyle(document.documentElement);
  return readLook(theme, (property) => style.getPropertyValue(property));
}

/** Where the cold open's reactor is on screen (Transcript.tsx, `.cold-reactor`), or null when no cold open shows. */
export function reactorPlace(): ReactorPlace | null {
  const box = document.querySelector(".cold-reactor")?.getBoundingClientRect();
  return box && box.width > 0 ? { top: box.top, size: box.width } : null;
}
