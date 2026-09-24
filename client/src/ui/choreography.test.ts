import { describe, expect, it } from "vitest";
import type { Message } from "../capture/port";
import {
  AT_HOME,
  PHASE_MS,
  hasArrived,
  onSignals,
  onTimeout,
  phaseDuration,
  reducedPhase,
  timeoutFor,
  WATCH_MIN_MS,
  withheld,
  type Machine,
  type Phase,
  type Signals,
} from "./choreography";
import { toLocalMessage, type LocalMessage } from "./messages";

const user: Message = { messageId: "u1", authoredAt: "2026-09-24T09:00:00Z", text: "hi", role: "user" };
const earlierReply: Message = {
  messageId: "a0",
  authoredAt: "2026-09-24T08:59:00Z",
  text: "before",
  role: "assistant",
  answers: ["u0"],
};
const reply: Message = {
  messageId: "a1",
  authoredAt: "2026-09-24T09:00:05Z",
  text: "hello",
  role: "assistant",
  answers: ["u1"],
};

const waiting: Signals = { active: true, arrived: false };
const answered: Signals = { active: false, arrived: true };
const unreachable: Signals = { active: false, arrived: false };

function run(machine: Machine, steps: Signals[]): Phase[] {
  const phases: Phase[] = [];
  let current = machine;
  for (const signals of steps) {
    current = onTimeout(current, signals);
    phases.push(current.phase);
  }
  return phases;
}

describe("PHASE_MS", () => {
  it("times exactly the phases that are not home or watching", () => {
    expect(Object.keys(PHASE_MS).sort()).toEqual(
      ["leaving", "landing", "running-out", "arriving", "running-back", "readying", "entering"].sort(),
    );
    expect(phaseDuration("home")).toBeUndefined();
    expect(phaseDuration("watching")).toBeUndefined();
    expect(phaseDuration("leaving")).toBe(2000);
  });
});

describe("the outward trip", () => {
  it("leaves home when a reply is in progress, remembering the replies already shown", () => {
    const messages = [toLocalMessage(earlierReply, "answered"), toLocalMessage(user, "stored")];
    const left = onSignals(AT_HOME, waiting, messages);
    expect(left.phase).toBe("leaving");
    expect([...(left.seen ?? [])]).toEqual(["a0"]);
  });

  it("stays home while nothing is in progress", () => {
    expect(onSignals(AT_HOME, unreachable, [])).toBe(AT_HOME);
  });

  it("runs out to the windmill and watches while the reply is still owed", () => {
    const left = onSignals(AT_HOME, waiting, []);
    expect(run(left, [waiting, waiting, waiting, waiting])).toEqual(["landing", "running-out", "arriving", "watching"]);
  });

  it("still goes to the windmill and sits when the reply lands while it is running out", () => {
    const left = onSignals(AT_HOME, waiting, []);
    expect(run(left, [waiting, waiting, answered, answered, answered])).toEqual([
      "landing",
      "running-out",
      "arriving",
      "watching",
      "running-back",
    ]);
  });
});

describe("watching", () => {
  const watching: Machine = { phase: "watching", seen: new Set(), settled: true };

  it("sits for at least WATCH_MIN_MS before a reply can call it home", () => {
    const sitting: Machine = { phase: "watching", seen: new Set(), settled: false };
    expect(timeoutFor(sitting)).toBe(WATCH_MIN_MS);
    expect(onSignals(sitting, answered, [])).toBe(sitting);
    expect(onTimeout(sitting, answered).phase).toBe("running-back");
  });

  it("keeps watching after the least sit while the reply is owed, then only a signal ends it", () => {
    const sitting: Machine = { phase: "watching", seen: new Set(), settled: false };
    const settled = onTimeout(sitting, waiting);
    expect(settled).toEqual(watching);
    expect(timeoutFor(settled)).toBeUndefined();
  });

  it("keeps watching while the reply is owed", () => {
    expect(onSignals(watching, waiting, [])).toBe(watching);
  });

  it("runs back when the reply arrives", () => {
    expect(onSignals(watching, answered, []).phase).toBe("running-back");
  });

  it("runs back empty-handed when the backend becomes unreachable", () => {
    expect(onSignals(watching, unreachable, []).phase).toBe("running-back");
  });

  it("runs back when a reply arrives even though a later message is still unanswered", () => {
    expect(onSignals(watching, { active: true, arrived: true }, []).phase).toBe("running-back");
  });
});

describe("the return trip", () => {
  it("runs back, readies itself, pounces into the ring, and is home with nothing remembered", () => {
    const back: Machine = { phase: "running-back", seen: new Set(["a0"]) };
    const phases = run(back, [answered, answered, answered]);
    expect(phases).toEqual(["readying", "entering", "home"]);
    expect(onTimeout({ phase: "entering", seen: new Set(["a0"]) }, answered)).toEqual(AT_HOME);
  });

  it("ignores signals until the timed phase ends", () => {
    for (const phase of ["leaving", "landing", "running-out", "arriving", "running-back", "readying", "entering"] as const) {
      const machine: Machine = { phase, seen: new Set() };
      expect(onSignals(machine, answered, [])).toBe(machine);
      expect(onSignals(machine, waiting, [])).toBe(machine);
    }
  });

  it("leaves home alone on a timeout", () => {
    expect(onTimeout(AT_HOME, waiting)).toBe(AT_HOME);
  });
});

describe("withheld", () => {
  const messages: LocalMessage[] = [
    toLocalMessage(earlierReply, "answered"),
    toLocalMessage(user, "answered"),
    toLocalMessage(reply, "answered"),
  ];

  it("hides the reply the cat has not brought home yet, and nothing else", () => {
    expect(withheld(messages, new Set(["a0"])).map((message) => message.messageId)).toEqual(["a0", "u1"]);
  });

  it("keeps a pending user message visible", () => {
    const pending = toLocalMessage({ ...user, messageId: "u2" }, "pending");
    expect(withheld([...messages, pending], new Set(["a0"])).map((message) => message.messageId)).toEqual([
      "a0",
      "u1",
      "u2",
    ]);
  });

  it("renders everything while the cat is home", () => {
    expect(withheld(messages, undefined)).toEqual(messages);
  });

  it("mirrors hasArrived", () => {
    expect(hasArrived(messages, new Set(["a0"]))).toBe(true);
    expect(hasArrived(messages, new Set(["a0", "a1"]))).toBe(false);
    expect(hasArrived(messages, undefined)).toBe(false);
  });
});

describe("reducedPhase", () => {
  it("draws the cat already watching, or not at all", () => {
    expect(reducedPhase(true)).toBe("watching");
    expect(reducedPhase(false)).toBe("home");
  });
});
