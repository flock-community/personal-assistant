import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { AndroidApp, PhoneSettings } from "./android";
import { readPhoneSettings } from "./android";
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

function bridge(json: string): AndroidApp {
  const noop = () => {};
  return {
    recordVoiceNote: noop,
    openVoiceNotes: noop,
    setTheme: noop,
    setAssistantName: noop,
    phoneSettings: () => json,
    setAddress: () => "",
    setTranscription: noop,
    setLanguage: noop,
    checkSpeechPack: noop,
    downloadSpeechPack: noop,
  };
}

describe("PhoneSettingsSection", () => {
  it("shows the address, the transcription with its language and pack, and the voice notes that wait", () => {
    const html = renderToStaticMarkup(<PhoneSettingsSection app={bridge(JSON.stringify(settings))} />);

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
    const html = renderToStaticMarkup(
      <PhoneSettingsSection app={bridge(JSON.stringify({ ...settings, transcription: "laptop", refused: 0 }))} />,
    );
    expect(html).not.toContain("Nederlands");
    expect(html).not.toContain("needs you");
  });

  it("shows nothing when the app gives no settings", () => {
    expect(renderToStaticMarkup(<PhoneSettingsSection app={bridge("null")} />)).toBe("");
    expect(readPhoneSettings(bridge("not json"))).toBeUndefined();
  });
});
