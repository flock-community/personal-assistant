import { describe, expect, it } from "vitest";
import { breathRate, deriveReactorState, spinRate, type ReactorSignals } from "./reactorState";

const RESTING: ReactorSignals = {
  unreachable: false,
  awaitingApproval: false,
  streaming: false,
  replying: false,
  composerHasText: false,
  posture: "WAITING",
};

describe("deriveReactorState", () => {
  it("stands by at the cold open", () => {
    expect(deriveReactorState(RESTING)).toBe("standby");
  });

  it("is online once the Session has utterances", () => {
    expect(deriveReactorState({ ...RESTING, posture: "ATTENDING" })).toBe("attending");
  });

  it("listens while the composer has text", () => {
    expect(deriveReactorState({ ...RESTING, composerHasText: true, posture: "ATTENDING" })).toBe("listening");
  });

  it("thinks while a reply is owed and none of it is on screen", () => {
    expect(deriveReactorState({ ...RESTING, replying: true, composerHasText: true })).toBe("thinking");
  });

  it("speaks while the draft streams", () => {
    expect(deriveReactorState({ ...RESTING, replying: true, streaming: true })).toBe("speaking");
  });

  it("asks for authorization over everything but a lost link", () => {
    expect(deriveReactorState({ ...RESTING, awaitingApproval: true, replying: true, streaming: true })).toBe("approval");
    expect(deriveReactorState({ ...RESTING, awaitingApproval: true, unreachable: true })).toBe("offline");
  });
});

describe("spinRate", () => {
  it("spins faster while thinking than at rest, and nearly stops offline", () => {
    expect(spinRate("thinking")).toBeGreaterThan(spinRate("standby"));
    expect(spinRate("offline")).toBeLessThan(spinRate("approval"));
  });

  it("turns visibly at rest, slower than while listening or working, and breathes calmly", () => {
    expect(spinRate("attending")).toBe(spinRate("standby"));
    expect(spinRate("standby")).toBeGreaterThan(1);
    expect(spinRate("standby")).toBeLessThan(spinRate("listening"));
    expect(spinRate("listening")).toBeLessThan(spinRate("thinking"));
    expect(spinRate("standby")).toBeLessThan(spinRate("speaking"));
    expect(breathRate("standby")).toBeLessThan(1);
    expect(breathRate("thinking")).toBe(spinRate("thinking"));
  });

  it("follows the model's pace while speaking, within a bound", () => {
    expect(spinRate("speaking", 60)).toBeGreaterThan(spinRate("speaking", 0));
    expect(spinRate("speaking", 10_000)).toBe(spinRate("speaking", 60));
  });
});
