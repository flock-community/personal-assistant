import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { AndroidApp, AndroidState, PhoneSettings } from "./android";
import { PhoneSettingsSection } from "./PhoneSettingsSection";

const settings: PhoneSettings = {
  address: "https://laptop.tailnet.ts.net",
  transcription: "phone",
  language: "en-US",
  languages: [
    { tag: "nl-NL", label: "Nederlands" },
    { tag: "en-US", label: "English" },
  ],
  speechPack: "available",
  waiting: 2,
  refused: 1,
  untranscribed: 0,
  recording: false,
};

function app(state: Partial<AndroidState>): AndroidApp {
  const held: AndroidState = { version: 2, calls: [], phone: undefined, addressRefused: undefined, shared: undefined, ...state };
  return { can: (call) => held.calls.includes(call), call: () => {}, state: () => held, subscribe: () => () => {} };
}

describe("PhoneSettingsSection", () => {
  it("shows the address, the transcription with its language and pack, and the voice notes that wait", () => {
    const html = renderToStaticMarkup(<PhoneSettingsSection app={app({ phone: settings })} />);

    expect(html).toContain("This phone");
    expect(html).toContain('value="https://laptop.tailnet.ts.net"');
    expect(html).toMatch(/aria-pressed="true"[^>]*>.*On this phone/);
    expect(html).toMatch(/aria-pressed="true"[^>]*>.*English/);
    expect(html).toContain("is not on the phone yet");
    expect(html).toContain(">Download<");
    expect(html).toContain("2 voice notes are waiting on this phone.");
    expect(html).toContain("1 voice note needs you on the Voice notes tab.");
  });

  it("leaves out the language while the laptop transcribes", () => {
    const html = renderToStaticMarkup(<PhoneSettingsSection app={app({ phone: { ...settings, transcription: "laptop", refused: 0 } })} />);
    expect(html).not.toContain("Nederlands");
    expect(html).not.toContain("needs you");
  });

  it("shows nothing until the app has given its settings", () => {
    expect(renderToStaticMarkup(<PhoneSettingsSection app={app({ version: undefined })} />)).toBe("");
  });

  it("shows why the app refused an address", () => {
    const html = renderToStaticMarkup(<PhoneSettingsSection app={app({ phone: settings, addressRefused: "Enter an https address." })} />);
    expect(html).toMatch(/role="alert"[^>]*>Enter an https address\./);
  });

  it("asks for an update of an app older than the client", () => {
    expect(renderToStaticMarkup(<PhoneSettingsSection app={app({ phone: settings })} />)).not.toContain("Update the app");
    expect(renderToStaticMarkup(<PhoneSettingsSection app={app({ phone: settings, version: 1 })} />)).toContain("Update the app");
  });

  it("offers Reload only in an app that can", () => {
    expect(renderToStaticMarkup(<PhoneSettingsSection app={app({ phone: settings })} />)).not.toContain(">Reload<");
    expect(renderToStaticMarkup(<PhoneSettingsSection app={app({ phone: settings, calls: ["reload"] })} />)).toContain(">Reload<");
  });
});
