import { describe, expect, it } from "vitest";
import type { ModelOption } from "../capture/port";
import { fitText, gb, startCell, startCommand } from "./models";

const option: ModelOption = {
  rank: 2,
  name: "Qwen3.8-27B",
  serveName: "Qwen3.8-27B-4bit",
  license: "Apache-2.0",
  sizeBytes: 16081488731,
  neededBytes: 18740677467,
  fit: "PERFECT",
  expertsOnCpu: false,
  recommended: true,
  onDisk: false,
  running: false,
};

describe("gb", () => {
  it("divides by 2^30 and shows one decimal", () => {
    expect(gb(27 * 2 ** 30)).toBe("27.0 GB");
    expect(gb(16081488731)).toBe("15.0 GB");
  });
});

describe("fitText", () => {
  it("words each label", () => {
    expect(fitText({ ...option, fit: "PERFECT" })).toBe("Fits easily");
    expect(fitText({ ...option, fit: "GOOD" })).toBe("Fits");
    expect(fitText({ ...option, fit: "MARGINAL" })).toBe("Fits, tight");
    expect(fitText({ ...option, fit: "TOO_TIGHT" })).toBe("Too large");
  });

  it("adds that the experts run on the CPU", () => {
    expect(fitText({ ...option, fit: "GOOD", expertsOnCpu: true })).toBe("Fits · experts on CPU");
  });
});

describe("startCommand", () => {
  it("forgets the running model, then serves the name make takes", () => {
    expect(startCommand(option)).toBe("make forget-model && make serve MODEL=Qwen3.8-27B-4bit");
  });
});

describe("startCell", () => {
  const onDisk = { ...option, onDisk: true };

  it("offers Use for a switchable backend and a model that is on disk and fits", () => {
    expect(startCell(true, onDisk)).toEqual({ kind: "use" });
    expect(startCell(true, { ...onDisk, fit: "MARGINAL" })).toEqual({ kind: "use" });
  });

  it("keeps the make command for a model that is not on disk", () => {
    expect(startCell(true, option)).toEqual({ kind: "command", command: startCommand(option) });
  });

  it("keeps the make command for a model on disk that is too large", () => {
    const tooLarge = { ...onDisk, fit: "TOO_TIGHT" as const };
    expect(startCell(true, tooLarge)).toEqual({ kind: "command", command: startCommand(tooLarge) });
  });

  it("shows nothing for the running model", () => {
    expect(startCell(true, { ...onDisk, running: true })).toEqual({ kind: "none" });
    expect(startCell(false, { ...option, running: true })).toEqual({ kind: "none" });
  });

  it("keeps the make command everywhere when the backend cannot switch", () => {
    expect(startCell(false, onDisk)).toEqual({ kind: "command", command: startCommand(onDisk) });
  });
});
