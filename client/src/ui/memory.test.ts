import { describe, expect, it } from "vitest";
import type { MemoryShortfall } from "../capture/port";
import { memoryLightText, modelOffers, shortfallSentence } from "./memory";

const shortfall = (over: Partial<MemoryShortfall> = {}): MemoryShortfall => ({
  model: "gemma-4-26b-a4b-it-4bit",
  modelGb: 15,
  ceilingGb: 14.64,
  fits: [],
  sizeUnknown: [],
  at: "2026-11-06T13:44:25Z",
  ...over,
});

describe("shortfallSentence", () => {
  it("names the model and both sizes", () => {
    expect(shortfallSentence(shortfall())).toBe("Not enough memory for gemma-4-26b-a4b-it-4bit — needs 15.0 GB, 14.6 GB free.");
  });

  it("leaves out the sizes the server did not give", () => {
    expect(shortfallSentence(shortfall({ modelGb: undefined }))).toBe("Not enough memory for gemma-4-26b-a4b-it-4bit — 14.6 GB free.");
    expect(shortfallSentence(shortfall({ modelGb: undefined, ceilingGb: undefined }))).toBe("Not enough memory for gemma-4-26b-a4b-it-4bit.");
  });
});

describe("modelOffers", () => {
  it("offers the models known to fit, and only those", () => {
    expect(modelOffers(shortfall({ fits: ["small"], sizeUnknown: ["new"] }))).toEqual([{ name: "small", label: "Switch to small" }]);
  });

  it("offers the models of unknown size when none is known to fit", () => {
    expect(modelOffers(shortfall({ sizeUnknown: ["new"] }))).toEqual([{ name: "new", label: "Try new (size unknown)" }]);
    expect(modelOffers(shortfall())).toEqual([]);
  });
});

describe("memoryLightText", () => {
  it("counts the waiting work when there is some", () => {
    expect(memoryLightText(0)).toBe("Memory");
    expect(memoryLightText(3)).toBe("Memory · 3 waiting");
  });
});
