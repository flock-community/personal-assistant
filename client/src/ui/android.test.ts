import { describe, expect, it } from "vitest";
import { ANDROID_CALLS, androidApp, androidStore, cssHex, outdated, readLook, storedVoiceNoteSession, voiceNotesNeedingUser, type AndroidApp } from "./android";

/** The object the app's WebView puts on window: what the client posts, and a way to post back as the app. */
function port() {
  const posted: unknown[] = [];
  const bridge = {
    postMessage: (message: string) => void posted.push(JSON.parse(message)),
    onmessage: null as ((event: { data: unknown }) => void) | null,
  };
  return { bridge, posted, fromApp: (message: unknown) => bridge.onmessage?.({ data: JSON.stringify(message) }) };
}

function connect(bridge: object): AndroidApp {
  const app = androidApp({ PersonalAssistantAndroid: bridge });
  if (!app) throw new Error("no app");
  return app;
}

describe("androidApp", () => {
  it("is absent in a browser", () => {
    expect(androidApp({})).toBeUndefined();
  });

  it("ignores something else under the name", () => {
    expect(androidApp({ PersonalAssistantAndroid: { recordVoiceNote: "no" } })).toBeUndefined();
    expect(androidApp({ PersonalAssistantAndroid: "no" })).toBeUndefined();
  });

  it("says hello, and posts each call as a message", () => {
    const { bridge, posted } = port();
    const app = connect(bridge);
    app.call("recordVoiceNote", { top: 120, size: 176 });
    app.call("setLanguage", "nl-NL");
    expect(posted).toEqual([
      { call: "hello", args: [] },
      { call: "recordVoiceNote", args: [{ top: 120, size: 176 }] },
      { call: "setLanguage", args: ["nl-NL"] },
    ]);
  });

  it("is one app per bridge, however often it is asked for", () => {
    const { bridge, posted } = port();
    const host = { PersonalAssistantAndroid: bridge };
    expect(androidApp(host)).toBe(androidApp(host));
    expect(posted).toEqual([{ call: "hello", args: [] }]);
  });

  it("knows nothing of the phone until the app says hello", () => {
    const { bridge, fromApp } = port();
    const app = connect(bridge);
    expect(app.state()).toMatchObject({ version: undefined, phone: undefined });
    let told = 0;
    app.subscribe(() => told++);

    fromApp({ hello: { version: 2, calls: ["hello", "recordVoiceNote"] }, phone: { address: null, waiting: 3 } });
    expect(app.state()).toMatchObject({ version: 2, phone: { waiting: 3 } });
    expect(told).toBe(1);

    fromApp({ phone: { address: null, waiting: 0 } });
    expect(app.state().phone?.waiting).toBe(0);
    expect(told).toBe(2);
  });

  it("makes no call the app did not list", () => {
    const { bridge, posted, fromApp } = port();
    const app = connect(bridge);
    expect(app.can("reload")).toBe(true);
    fromApp({ hello: { version: 2, calls: ["hello", "recordVoiceNote"] } });

    expect(app.can("reload")).toBe(false);
    expect(app.can("recordVoiceNote")).toBe(true);
    app.call("reload");
    expect(posted).toEqual([{ call: "hello", args: [] }]);
  });

  it("holds the app's refusal of an address until the next address is sent", () => {
    const { bridge, fromApp } = port();
    const app = connect(bridge);
    app.call("setAddress", "laptop");
    fromApp({ addressRefused: "Enter an https address." });
    expect(app.state().addressRefused).toBe("Enter an https address.");

    app.call("setAddress", "https://laptop.tailnet.ts.net");
    expect(app.state().addressRefused).toBeUndefined();
  });

  it("ignores a message it cannot read", () => {
    const { bridge } = port();
    const app = connect(bridge);
    const before = app.state();
    bridge.onmessage?.({ data: "not json" });
    bridge.onmessage?.({ data: "[1]" });
    bridge.onmessage?.({ data: JSON.stringify({ hello: { version: "2" } }) });
    expect(app.state()).toBe(before);
  });

  it("sees text shared again after it took the same text before", () => {
    const { bridge, fromApp } = port();
    const app = connect(bridge);
    const link = "https://example.com/article";
    fromApp({ hello: { version: 2, calls: [...ANDROID_CALLS] }, phone: { waiting: 0 }, shared: link });
    expect(app.state().shared).toBe(link);
    const seen: (string | undefined)[] = [];
    app.subscribe(() => seen.push(app.state().shared));

    // The client takes the text into its composer. The app forgets it and posts nothing (MainActivity.takeShared).
    app.call("takeShared");
    // The user shares the same link once more: the app posts it with its state, as for any share.
    fromApp({ phone: { waiting: 0 }, shared: link });

    // App.tsx offers a share when the shared text changes: the text must have been gone in between.
    expect(seen).toEqual([undefined, link]);
  });

  it("is not outdated before the app said hello, nor at this client's version", () => {
    const { bridge, fromApp } = port();
    const app = connect(bridge);
    expect(outdated(app.state())).toBe(false);
    fromApp({ hello: { version: 2, calls: [] } });
    expect(outdated(app.state())).toBe(false);
  });
});

describe("an app from before the message bridge", () => {
  function legacy(settings: object = { address: null, waiting: 1 }) {
    const calls: unknown[][] = [];
    const listeners: (() => void)[] = [];
    const state = { settings };
    const bridge = {
      recordVoiceNote: () => calls.push(["recordVoiceNote"]),
      openVoiceNotes: () => calls.push(["openVoiceNotes"]),
      setTheme: (theme: string) => calls.push(["setTheme", theme]),
      setAssistantName: (name: string) => calls.push(["setAssistantName", name]),
      phoneSettings: () => JSON.stringify(state.settings),
      setAddress: (address: string) => (address.startsWith("https://") ? "" : "Enter an https address."),
      setTranscription: (key: string) => calls.push(["setTranscription", key]),
    };
    const host = {
      PersonalAssistantAndroid: bridge,
      addEventListener: (_: string, listener: () => void) => listeners.push(listener),
    };
    const app = androidApp(host);
    if (!app) throw new Error("no app");
    return { app, calls, state, changed: () => listeners.forEach((listener) => listener()) };
  }

  it("is spoken to through its methods, and is outdated", () => {
    const { app, calls } = legacy();
    app.call("recordVoiceNote", { top: 1, size: 2 });
    app.call("setLook", { theme: "gilded", colors: { page: "#f4f5f7ff" } });
    app.call("setAssistantName", "Sam");
    expect(calls).toEqual([["recordVoiceNote"], ["setTheme", "gilded"], ["setAssistantName", "Sam"]]);
    expect(outdated(app.state())).toBe(true);
  });

  it("is not asked for what it lacks", () => {
    const { app, calls } = legacy();
    expect(app.can("reload")).toBe(false);
    expect(app.can("setLanguage")).toBe(false);
    app.call("reload");
    app.call("setLanguage", "nl-NL");
    expect(calls).toEqual([]);
  });

  it("gives its settings at once, and again when it fires its event", () => {
    const { app, state, changed } = legacy();
    expect(app.state().phone?.waiting).toBe(1);
    state.settings = { address: null, waiting: 0 };
    changed();
    expect(app.state().phone?.waiting).toBe(0);
  });

  it("answers an address at once", () => {
    const { app } = legacy();
    app.call("setAddress", "laptop");
    expect(app.state().addressRefused).toBe("Enter an https address.");
    app.call("setAddress", "https://laptop.tailnet.ts.net");
    expect(app.state().addressRefused).toBeUndefined();
  });
});

describe("the look", () => {
  it("writes every hex form as #rrggbbaa", () => {
    expect(cssHex(" #4FD8FF ")).toBe("#4fd8ffff");
    expect(cssHex("#4fd8ff47")).toBe("#4fd8ff47");
    expect(cssHex("#fff")).toBe("#ffffffff");
    expect(cssHex("#fff8")).toBe("#ffffff88");
    expect(cssHex("transparent")).toBeUndefined();
    expect(cssHex("#12345")).toBeUndefined();
  });

  it("reads the tokens of the page, and leaves out one it cannot read", () => {
    const tokens: Record<string, string> = { "--color-page": "#03070d", "--color-line": "#4fd8ff47", "--color-glow": "red" };
    const look = readLook("jarvis", (property) => tokens[property] ?? "");
    expect(look).toEqual({ theme: "jarvis", colors: { page: "#03070dff", line: "#4fd8ff47" } });
  });
});

describe("the voice notes on the phone", () => {
  it("counts those that need the user, and not those that only wait", () => {
    const { bridge, fromApp } = port();
    const app = connect(bridge);
    expect(voiceNotesNeedingUser(app.state())).toBe(0);
    fromApp({ phone: { waiting: 4, refused: 1, untranscribed: 2 } });
    expect(voiceNotesNeedingUser(app.state())).toBe(3);
  });

  it("offers the session of the newest stored voice note, and none in an app that tells none", () => {
    const { bridge, fromApp } = port();
    const app = connect(bridge);
    fromApp({ phone: { waiting: 0 } });
    expect(storedVoiceNoteSession(app.state())).toBeUndefined();
    fromApp({ phone: { waiting: 0, storedIn: ["older", "newer"] } });
    expect(storedVoiceNoteSession(app.state())).toBe("newer");
    fromApp({ phone: { waiting: 0, storedIn: [] } });
    expect(storedVoiceNoteSession(app.state())).toBeUndefined();
  });

  it("is nothing outside the app", () => {
    const [subscribe, snapshot] = androidStore(undefined);
    expect(snapshot()).toBeUndefined();
    expect(voiceNotesNeedingUser(snapshot())).toBe(0);
    subscribe(() => {})();
  });
});
