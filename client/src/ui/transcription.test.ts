import { describe, expect, it } from "vitest";
import { VIEW } from "./transcription.fixture";
import { laptopNote, ready, size } from "./transcription";


describe("transcription", () => {
  it("gives sizes in decimal units", () => {
    expect(size(487_601_967)).toBe("488 MB");
    expect(size(1_624_555_275)).toBe("1.6 GB");
  });

  it("tells the phone why the laptop does not transcribe, and nothing while it does", () => {
    expect(ready(VIEW)).toBe(true);
    expect(laptopNote(VIEW)).toBeUndefined();
    expect(laptopNote({ ...VIEW, enabled: false })).toContain("switched off on the laptop");
    expect(laptopNote({ ...VIEW, program: undefined })).toContain("not installed on the laptop");
    expect(laptopNote({ ...VIEW, model: "small" })).toContain("not installed on the laptop");
    // A server make whisper runs transcribes with its own model, installed or not here.
    expect(laptopNote({ ...VIEW, model: "small", program: undefined, server: "elsewhere" })).toBeUndefined();
  });
});
