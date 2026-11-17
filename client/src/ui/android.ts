/**
 * The bridge of the Android app (ADR 0044), which shows this client in its Assistant tab and puts
 * `window.PersonalAssistantAndroid` on pages of the assistant's origin. Absent in a browser and in the desktop app.
 */
export interface AndroidApp {
  /** Starts a voice note on the Voice notes tab, as the side button does (ADR 0034). */
  recordVoiceNote(): void;
  /** Switches to the Voice notes tab. */
  openVoiceNotes(): void;
  /** Tells the app the client's theme, so the Voice notes tab and the system bars wear the same one. */
  setTheme(theme: string): void;
  /** Tells the app the assistant's name (ADR 0035), for the header of the Voice notes tab. */
  setAssistantName(name: string): void;
  /** This phone's settings as JSON: PhoneSettings, or "null". */
  phoneSettings(): string;
  /** Takes the address and loads the client from it. Returns why not, or an empty string. */
  setAddress(address: string): string;
  setTranscription(transcription: string): void;
  setLanguage(tag: string): void;
  checkSpeechPack(): void;
  downloadSpeechPack(): void;
}

/** The name of the bridge on window. android-bridge/contract.json holds it, and the app's tests check it. */
export const ANDROID_GLOBAL = "PersonalAssistantAndroid";

/** The app fires this on window when a setting or a voice note on the phone changed. */
export const ANDROID_CHANGED = "personal-assistant-android";

/** Every method of the bridge, for the contract tests. The type check fails when one of AndroidApp is missing. */
export const ANDROID_METHODS = [
  "checkSpeechPack",
  "downloadSpeechPack",
  "openVoiceNotes",
  "phoneSettings",
  "recordVoiceNote",
  "setAddress",
  "setAssistantName",
  "setLanguage",
  "setTheme",
  "setTranscription",
] as const satisfies readonly (keyof AndroidApp)[];
type Unlisted = Exclude<keyof AndroidApp, (typeof ANDROID_METHODS)[number]>;
export const ANDROID_METHODS_COMPLETE: [Unlisted] extends [never] ? true : never = true;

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
}

export function androidApp(host: object = globalThis): AndroidApp | undefined {
  const bridge = (host as Record<string, Partial<AndroidApp> | undefined>)[ANDROID_GLOBAL];
  if (!bridge || typeof bridge.recordVoiceNote !== "function") return undefined;
  return bridge as AndroidApp;
}

export function readPhoneSettings(app: AndroidApp): PhoneSettings | undefined {
  try {
    const parsed = JSON.parse(app.phoneSettings()) as PhoneSettings | null;
    return parsed ?? undefined;
  } catch {
    return undefined;
  }
}
