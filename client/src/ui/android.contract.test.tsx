import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { ANDROID_CHANGED, ANDROID_GLOBAL, ANDROID_METHODS, androidApp, readPhoneSettings, type AndroidApp } from "./android";
import contract from "./android-bridge/contract.json";
import phoneSettings from "./android-bridge/phone-settings.json?raw";
import { PACK_TEXT, PhoneSettingsSection, TRANSCRIPTIONS } from "./PhoneSettingsSection";
import { THEMES } from "./theme";

// The client's half of the bridge contract with the Android app (android-bridge/README.md). The app's half is
// BridgeContractTest in android/app/src/test.

/** A bridge with exactly the contract's methods, as the app's WebView puts it on window. */
function contractBridge(): AndroidApp {
  const bridge = Object.fromEntries(contract.methods.map((name) => [name, () => ""])) as unknown as AndroidApp;
  bridge.phoneSettings = () => phoneSettings;
  return bridge;
}

describe("the Android bridge contract", () => {
  it("names the bridge and its change event as the app does", () => {
    expect(ANDROID_GLOBAL).toBe(contract.global);
    expect(ANDROID_CHANGED).toBe(contract.changedEvent);
  });

  it("has exactly the methods the app has", () => {
    expect([...ANDROID_METHODS].sort()).toEqual([...contract.methods].sort());
  });

  it("sends and shows only values the app knows", () => {
    expect(TRANSCRIPTIONS.map(([key]) => key)).toEqual(contract.transcriptions);
    expect(Object.keys(PACK_TEXT)).toEqual(contract.speechPacks);
    expect([...THEMES]).toEqual(contract.themes);
  });

  it("finds the app's bridge under the contract's name", () => {
    expect(androidApp({ [contract.global]: contractBridge() })).toBeDefined();
  });

  it("reads the settings JSON the app writes, every field", () => {
    const read = readPhoneSettings(contractBridge());
    expect(read).toEqual(JSON.parse(phoneSettings));
    expect(Object.keys(read ?? {}).sort()).toEqual(
      ["address", "languages", "language", "recording", "refused", "speechPack", "transcription", "untranscribed", "waiting"].sort(),
    );
  });

  it("shows the app's settings in This phone", () => {
    const html = renderToStaticMarkup(<PhoneSettingsSection app={contractBridge()} />);
    expect(html).toContain('value="https://laptop.tailnet.ts.net"');
    expect(html).toContain("Nederlands");
    expect(html).toContain("2 voice notes are waiting on this phone.");
  });
});
