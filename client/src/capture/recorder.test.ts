import { describe, expect, it } from "vitest";
import { downsample, encodeWav, WHISPER_RATE } from "./recorder";

describe("recorder", () => {
  it("writes mono 16-bit PCM at 16 kHz with a header whisper-server reads", () => {
    const wav = new DataView(encodeWav(new Float32Array([0, 1, -1, 0.5]), WHISPER_RATE));
    const text = (at: number) => String.fromCharCode(...[0, 1, 2, 3].map((i) => wav.getUint8(at + i)));

    expect([text(0), text(8), text(12), text(36)]).toEqual(["RIFF", "WAVE", "fmt ", "data"]);
    expect(wav.byteLength).toBe(44 + 8);
    expect(wav.getUint32(4, true)).toBe(36 + 8);
    expect([wav.getUint16(20, true), wav.getUint16(22, true), wav.getUint32(24, true), wav.getUint16(34, true)]).toEqual([1, 1, 16000, 16]);
    expect([0, 1, 2, 3].map((i) => wav.getInt16(44 + 2 * i, true))).toEqual([0, 32767, -32768, 16383]);
  });

  it("brings 48 kHz down to 16 kHz by the mean of every three samples", () => {
    expect(Array.from(downsample(new Float32Array([0.3, 0.6, 0.9, -0.3, 0, 0.3, 1]), 48_000, 16_000)).map((v) => +v.toFixed(3))).toEqual([0.6, 0]);
    const same = new Float32Array([0.1]);
    expect(downsample(same, 16_000, 16_000)).toBe(same);
  });

  it("handles a rate that is not a whole multiple, such as 44.1 kHz", () => {
    const second = new Float32Array(44_100).fill(0.25);
    const out = downsample(second, 44_100, 16_000);
    expect(out.length).toBe(16_000);
    expect(out.every((v) => Math.abs(v - 0.25) < 1e-6)).toBe(true);
  });
});
