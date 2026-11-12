import { describe, expect, it } from "vitest";
import { androidApp } from "./android";

describe("androidApp", () => {
  it("is absent in a browser", () => {
    expect(androidApp({})).toBeUndefined();
  });

  it("is the bridge the Android app put on the page", () => {
    const calls: string[] = [];
    const bridge = {
      recordVoiceNote: () => calls.push("record"),
      openRecorder: () => calls.push("recorder"),
      setTheme: (theme: string) => calls.push(theme),
    };
    const app = androidApp({ PersonalAssistantAndroid: bridge });
    app?.recordVoiceNote();
    app?.setTheme("gilded");
    expect(calls).toEqual(["record", "gilded"]);
  });

  it("ignores something else under the name", () => {
    expect(androidApp({ PersonalAssistantAndroid: { recordVoiceNote: "no" } })).toBeUndefined();
  });
});
