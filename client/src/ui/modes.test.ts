import { describe, expect, it } from "vitest";
import type { ModeCatalog, ModeInfo } from "../capture/port";
import {
  BUILT_IN_CATALOG,
  composerMode,
  heldMode,
  hold,
  isChanged,
  loadCachedCatalog,
  loadHeldModes,
  menuModes,
  modeChanges,
  modeCommand,
  modeInfo,
  moveMode,
  newMode,
  promptFits,
  promptLimit,
  refusedField,
  release,
  resetMode,
  saveCachedCatalog,
  saveHeldModes,
  sessionMode,
  switchMode,
} from "./modes";

const coach: ModeInfo = {
  id: "c0ffee",
  name: "Coach",
  symbol: "!",
  description: "Cheers you on",
  command: "coach",
  prompt: "You coach.",
  retired: false,
};

const allOn: ModeCatalog = { ...BUILT_IN_CATALOG, modes: BUILT_IN_CATALOG.modes.map((mode) => ({ ...mode, retired: false })) };

function catalogWith(edit: (modes: ModeInfo[]) => ModeInfo[], defaults: Partial<ModeCatalog> = {}): ModeCatalog {
  return { ...allOn, ...defaults, modes: edit(allOn.modes.map((mode) => ({ ...mode }))) };
}

const retiredPlan = catalogWith((modes) => modes.map((mode) => (mode.id === "PLAN" ? { ...mode, retired: true } : mode)));

function memory() {
  const values = new Map<string, string>();
  return { values, storage: { getItem: (k: string) => values.get(k) ?? null, setItem: (k: string, v: string) => void values.set(k, v) } };
}

describe("modeCommand", () => {
  it("switches on a whole line that is the command of a mode in the menu", () => {
    expect(modeCommand("/plan", allOn)).toBe("PLAN");
    expect(modeCommand(" /DUMP ", allOn)).toBe("BRAINDUMP");
    expect(modeCommand("/coach", catalogWith((modes) => [...modes, coach]))).toBe("c0ffee");
  });

  it("leaves any other line, and the command of a retired mode, to be sent", () => {
    expect(modeCommand("/plan the move", allOn)).toBeUndefined();
    expect(modeCommand("plan", allOn)).toBeUndefined();
    expect(modeCommand("/shout", allOn)).toBeUndefined();
    expect(modeCommand("/plan", retiredPlan)).toBeUndefined();
  });
});

describe("the session's mode", () => {
  it("is the mode of the last message from the user, else the default for a new session", () => {
    const answerFirst = { ...allOn, sessionDefault: "ANSWER" };
    expect(sessionMode([], answerFirst)).toBe("ANSWER");
    expect(sessionMode([{ role: "user", mode: "PLAN" }, { role: "assistant" }], answerFirst)).toBe("PLAN");
  });

  it("falls back to the default when the last message's mode was retired or is unknown", () => {
    expect(sessionMode([{ role: "user", mode: "PLAN" }], retiredPlan)).toBe("SPARRING");
    expect(sessionMode([{ role: "user", mode: "gone" }], allOn)).toBe("SPARRING");
  });

  it("gives way to a held switch while that switch is in the menu", () => {
    expect(composerMode("REFLECT", [{ role: "user", mode: "PLAN" }], allOn)).toBe("REFLECT");
    expect(composerMode("PLAN", [], retiredPlan)).toBe("SPARRING");
  });
});

describe("modeChanges", () => {
  it("marks the user's messages whose mode differs from the one before, the first compared with the default", () => {
    const messages = [
      { messageId: "1", role: "user" as const, mode: "SPARRING" },
      { messageId: "2", role: "assistant" as const },
      { messageId: "3", role: "user" as const, mode: "PLAN" },
      { messageId: "4", role: "user" as const, mode: "PLAN" },
      { messageId: "5", role: "user" as const, mode: "SPARRING" },
    ];
    expect([...modeChanges(messages, allOn)]).toEqual(["3", "5"]);
    expect([...modeChanges(messages, { ...allOn, sessionDefault: "PLAN" })]).toEqual(["1", "3", "5"]);
  });
});

describe("the catalog", () => {
  it("offers only the modes not retired, and names a retired or unknown mode for a label", () => {
    expect(menuModes(retiredPlan).map((mode) => mode.id)).not.toContain("PLAN");
    expect(modeInfo(retiredPlan, "PLAN").name).toBe("Plan");
    expect(modeInfo(BUILT_IN_CATALOG, "gone")).toMatchObject({ name: "gone", retired: true });
  });

  it("is cached for the next start, and a broken cache gives the built-in modes", () => {
    const { values, storage } = memory();
    expect(loadCachedCatalog(storage)).toBe(BUILT_IN_CATALOG);
    const saved = catalogWith((modes) => [coach, ...modes], { sessionDefault: "c0ffee" });
    saveCachedCatalog(saved, storage);
    expect(loadCachedCatalog(storage)).toEqual(saved);
    values.set("pa.modes", JSON.stringify({ modes: [], sessionDefault: "X" }));
    expect(loadCachedCatalog(storage)).toBe(BUILT_IN_CATALOG);
    values.set("pa.modes", "{not json");
    expect(loadCachedCatalog(storage)).toBe(BUILT_IN_CATALOG);
  });

  it("adds a mode with a fresh name, a letters-only command and a lowercase id", () => {
    const mode = newMode(BUILT_IN_CATALOG, () => "AB-12");
    expect(mode).toMatchObject({ id: "ab-12", name: "Mode 7", command: "modeg", prompt: "", retired: false });
    expect(mode.command).toMatch(/^[a-z]+$/);
  });

  it("resets a built-in mode to what it comes with and tells a changed one apart", () => {
    const builtIn = { name: "Plan", symbol: "→", description: "Steps", command: "plan", prompt: "You plan." };
    const edited: ModeInfo = { id: "PLAN", ...builtIn, prompt: "You plan fast.", retired: false, builtIn };
    expect(isChanged(edited)).toBe(true);
    expect(isChanged(resetMode(edited))).toBe(false);
    expect(resetMode(coach)).toBe(coach);
  });

  it("moves a mode within bounds", () => {
    expect(moveMode(BUILT_IN_CATALOG, 0, 1).modes.map((m) => m.id).slice(0, 2)).toEqual(["BRAINDUMP", "SPARRING"]);
    expect(moveMode(BUILT_IN_CATALOG, 0, -1)).toBe(BUILT_IN_CATALOG);
  });

  it("lets any Mode leave the menu but the last, and passes a default that leaves to the first Mode still in it", () => {
    const answer = switchMode(BUILT_IN_CATALOG, 2, true);
    const noSparring = switchMode(answer, 0, false);
    expect(menuModes(noSparring).map((mode) => mode.id)).toEqual(["BRAINDUMP", "ANSWER"]);
    expect(noSparring.sessionDefault).toBe("BRAINDUMP");
    expect(noSparring.voiceNoteDefault).toBe("BRAINDUMP");

    const onlyAnswer = switchMode(noSparring, 1, false);
    expect(menuModes(onlyAnswer).map((mode) => mode.id)).toEqual(["ANSWER"]);
    expect([onlyAnswer.sessionDefault, onlyAnswer.voiceNoteDefault]).toEqual(["ANSWER", "ANSWER"]);
    expect(switchMode(onlyAnswer, 2, false)).toBe(onlyAnswer);
  });

  it("offers only Sparring and Braindump until the user switches another built-in Mode on", () => {
    expect(menuModes(BUILT_IN_CATALOG).map((mode) => mode.id)).toEqual(["SPARRING", "BRAINDUMP"]);
  });

  it("limits a prompt to the room the backend reports under the framing cap, before it is sent", () => {
    const tight: ModeCatalog = { ...BUILT_IN_CATALOG, promptLimit: 800 };
    expect(promptLimit(tight)).toBe(800);
    expect(promptLimit(BUILT_IN_CATALOG)).toBe(2000);
    expect(promptFits("x".repeat(800), promptLimit(tight))).toBe(true);
    expect(promptFits("x".repeat(801), promptLimit(tight))).toBe(false);
    expect(promptFits("x".repeat(1500), promptLimit(BUILT_IN_CATALOG))).toBe(true);
    expect(promptFits("   ", 2000)).toBe(false);
  });

  it("reads the field a refusal names", () => {
    expect(refusedField("modes[2].command")).toEqual({ index: 2, field: "command" });
    expect(refusedField("sessionDefault")).toEqual({ field: "sessionDefault" });
    expect(refusedField(undefined)).toBeUndefined();
  });
});

describe("held switches", () => {
  it("are kept per session until the next message, and a switch back to the session's own mode holds nothing", () => {
    const keys = { sessionId: "s1", clientGroupRef: "ref" };
    const held = hold({ s2: "DECIDE" }, keys, "PLAN", "SPARRING");
    expect(held).toEqual({ s1: "PLAN", s2: "DECIDE" });
    expect(heldMode(held, keys)).toBe("PLAN");
    expect(hold(held, keys, "SPARRING", "SPARRING")).toEqual({ s2: "DECIDE" });
    expect(release(held, keys)).toEqual({ s2: "DECIDE" });
  });

  it("survive the backend minting the session's id after the switch", () => {
    const before = hold({}, { clientGroupRef: "ref" }, "BRAINDUMP", "SPARRING");
    expect(before).toEqual({ "group:ref": "BRAINDUMP" });
    const after = { sessionId: "s1", clientGroupRef: "ref" };
    expect(heldMode(before, after)).toBe("BRAINDUMP");
    expect(release(before, after)).toEqual({});
    expect(heldMode(before, { sessionId: "s1", clientGroupRef: "other" })).toBeUndefined();
  });

  it("survive a reload through storage, and values that are not ids are dropped", () => {
    const { values, storage } = memory();
    saveHeldModes({ s1: "DECIDE" }, storage);
    expect(loadHeldModes(storage)).toEqual({ s1: "DECIDE" });
    values.set("pa.held-modes", JSON.stringify({ s1: "DECIDE", s2: 7 }));
    expect(loadHeldModes(storage)).toEqual({ s1: "DECIDE" });
    values.set("pa.held-modes", "{not json");
    expect(loadHeldModes(storage)).toEqual({});
  });
});
