import { readFileSync } from "node:fs";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ANDROID_CALLS, ANDROID_GLOBAL, BRIDGE_VERSION, LOOK_COLORS, androidApp, cssHex, readLook, type AndroidApp, type Look } from "./android";
import contract from "./android-bridge/contract.json";
import messages from "./android-bridge/messages.json";
import phoneSettings from "./android-bridge/phone-settings.json?raw";
import { PACK_TEXT, PhoneSettingsSection, TRANSCRIPTIONS } from "./PhoneSettingsSection";
import { THEMES } from "./theme";

// The client's half of the bridge contract with the Android app (android-bridge/README.md). The app's half is
// BridgeContractTest in android/app/src/test.

/** The app as the contract describes it: it takes what the client posts and has said hello. */
function contractApp(): { app: AndroidApp; posted: unknown[] } {
  const posted: unknown[] = [];
  const bridge = {
    postMessage: (message: string) => void posted.push(JSON.parse(message)),
    onmessage: null as ((event: { data: unknown }) => void) | null,
  };
  const app = androidApp({ [contract.global]: bridge });
  if (!app) throw new Error("the client did not find the bridge under the contract's name");
  bridge.onmessage?.({ data: JSON.stringify(messages.fromApp.hello) });
  return { app, posted };
}

/** The contract's example of a look. */
const EXAMPLE_LOOK = messages.fromClient.find((message) => message.call === "setLook")?.args[0] as unknown as Look;

describe("the Android bridge contract", () => {
  it("names the bridge and its version as the app does", () => {
    expect(ANDROID_GLOBAL).toBe(contract.global);
    expect(BRIDGE_VERSION).toBe(contract.version);
  });

  it("has exactly the calls the app has", () => {
    expect([...ANDROID_CALLS].sort()).toEqual([...contract.calls].sort());
    expect(messages.fromApp.hello.hello.calls).toEqual(contract.calls);
  });

  it("sends and shows only values the app knows", () => {
    expect(TRANSCRIPTIONS.map(([key]) => key)).toEqual(contract.transcriptions);
    expect(Object.keys(PACK_TEXT)).toEqual(contract.speechPacks);
    expect([...LOOK_COLORS]).toEqual(contract.lookColors);
  });

  it("posts each call as the contract's example of it", () => {
    const { app, posted } = contractApp();
    posted.length = 0;
    app.call("hello");
    app.call("recordVoiceNote", { top: 120.5, size: 176 });
    app.call("openVoiceNotes", null);
    app.call("setLook", EXAMPLE_LOOK);
    app.call("setAssistantName", "Milo");
    app.call("setAddress", "https://desk.tailnet.ts.net");
    app.call("setTranscription", "phone");
    app.call("setLanguage", "en-US");
    app.call("checkSpeechPack");
    app.call("downloadSpeechPack");
    app.call("reload");
    app.call("dismissVoiceNotes");
    app.call("takeShared");
    expect(posted).toEqual(messages.fromClient);
    expect(messages.fromClient.map((message) => message.call).sort()).toEqual([...contract.calls].sort());
  });

  it("reads what the app posts, every field of the phone's settings", () => {
    const { app } = contractApp();
    const state = app.state();
    expect(state.version).toBe(contract.version);
    expect(state.phone).toEqual(JSON.parse(phoneSettings));
    expect(Object.keys(state.phone ?? {}).sort()).toEqual(
      ["address", "languages", "language", "recording", "refused", "speechPack", "storedIn", "transcription", "untranscribed", "waiting"].sort(),
    );
  });

  it("reads text that was shared to the app, and that it is gone once the app says so", () => {
    const posted: unknown[] = [];
    const bridge = { postMessage: (message: string) => void posted.push(message), onmessage: null as ((event: { data: unknown }) => void) | null };
    const app = androidApp({ [contract.global]: bridge });
    bridge.onmessage?.({ data: JSON.stringify(messages.fromApp.shared) });
    expect(app?.state().shared).toBe(messages.fromApp.shared.shared);
    bridge.onmessage?.({ data: JSON.stringify({ phone: messages.fromApp.shared.phone }) });
    expect(app?.state().shared).toBeUndefined();
  });

  it("shows the app's settings in This phone", () => {
    const html = renderToStaticMarkup(<PhoneSettingsSection app={contractApp().app} />);
    expect(html).toContain('value="https://laptop.tailnet.ts.net"');
    expect(html).toContain("Nederlands");
    expect(html).toContain("2 voice notes are waiting on this phone.");
    expect(html).not.toContain("Update the app");
  });

  it("gives the app every colour of the look, in each theme, as app.css writes them", () => {
    // The tokens of app.css as a page computes them: the root's, then the theme's own over them, with var() resolved.
    const css = readFileSync(new URL("./app.css", import.meta.url), "utf8");
    const declared = (block: string) => Object.fromEntries([...block.matchAll(/(--color-[a-z-]+):\s*([^;]+);/g)].map((match) => [match[1] ?? "", (match[2] ?? "").trim()]));
    const root = declared(/@theme\s*(?:static\s*)?\{([^}]*)\}/.exec(css)?.[1] ?? "");
    for (const theme of THEMES) {
      const own = theme === "jarvis" ? {} : declared(new RegExp(`:root\\[data-theme="${theme}"\\]\\s*\\{([^}]*)\\}`).exec(css)?.[1] ?? "");
      const tokens: Record<string, string> = { ...root, ...own };
      const computed = (property: string): string => {
        const value = tokens[property] ?? "";
        const reference = /^var\((--[a-z-]+)\)$/.exec(value)?.[1];
        return reference ? computed(reference) : value;
      };
      const look = readLook(theme, computed);
      expect(Object.keys(look.colors), theme).toEqual(contract.lookColors);
      for (const color of Object.values(look.colors)) expect(cssHex(color)).toBe(color);
    }
    // The contract's example of a look is Gilded's, so the app's tests draw with the colours the client sends.
    const gilded = { ...root, ...declared(/:root\[data-theme="gilded"\]\s*\{([^}]*)\}/.exec(css)?.[1] ?? "") };
    const resolve = (property: string): string => {
      const value = gilded[property] ?? "";
      const reference = /^var\((--[a-z-]+)\)$/.exec(value)?.[1];
      return reference ? resolve(reference) : value;
    };
    expect(readLook("gilded", resolve)).toEqual(EXAMPLE_LOOK);
  });
});
