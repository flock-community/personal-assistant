import { describe, expect, it } from "vitest";
import type { ModeCatalog, ModeInfo } from "../capture/port";
import { blockingProblems } from "./ModesSection";
import { BUILT_IN_CATALOG } from "./modes";

const coach: ModeInfo = {
  id: "c0ffee",
  name: "Coach",
  symbol: "!",
  description: "",
  command: "coach",
  prompt: "You coach: cheer the user on.",
  retired: false,
};

const withPrompts = (catalog: ModeCatalog, prompt: string): ModeCatalog => ({
  ...catalog,
  modes: catalog.modes.map((mode) => ({ ...mode, prompt })),
});

describe("blockingProblems", () => {
  it("names the Mode that keeps Save off, also when it is not the one the user added", () => {
    const catalog: ModeCatalog = { ...withPrompts(BUILT_IN_CATALOG, "x".repeat(300)), promptLimit: 319 };
    const tight = { ...catalog, modes: [...catalog.modes.map((mode, at) => (at === 1 ? { ...mode, prompt: "x".repeat(400) } : mode)), coach] };

    expect(blockingProblems(tight)).toEqual([
      "Braindump: A prompt is 1 to 319 characters: a longer one does not fit in the assistant's standing instructions.",
    ]);
  });

  it("does not hold a retired Mode's prompt to the room under the framing cap", () => {
    const catalog: ModeCatalog = { ...withPrompts(BUILT_IN_CATALOG, "x".repeat(400)), promptLimit: 319 };
    const retired = { ...catalog, modes: catalog.modes.map((mode) => ({ ...mode, retired: mode.id !== "SPARRING" })) };
    const sparring = { ...retired, modes: retired.modes.map((mode, at) => (at === 0 ? { ...mode, prompt: "Spar." } : mode)) };

    expect(blockingProblems(sparring)).toEqual([]);
  });
});
