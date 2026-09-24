/**
 * The reply choreography: while the assistant replies, the Mykonos cat
 * leaves its medallion, runs to a windmill, watches the sails, and runs
 * back. This file is the machine; ReplyStage.tsx draws it.
 *
 * It is the *indicator* that moves, not the cat's posture. PER-32 keeps
 * `derivePosture` (./posture.ts) a pure function of two layout booleans,
 * and nothing here reaches it: the phase below is a property of the reply
 * indicator element, which happens to be drawn as the same cat.
 *
 * The cat is never mirrored (Cat.tsx, rule 1), so it cannot run back the
 * way it came. The return trip wraps: it leaves the strip on the right and
 * re-enters from the left, still facing right, before leaping into the
 * ring.
 *
 * Pure and React-free so the transitions are unit-testable without a DOM.
 * The hook (useReplyChoreography.ts) feeds it signals and timers.
 */

import type { LocalMessage } from "./messages";

export type Phase =
  | "home"
  | "leaving"
  | "running-out"
  | "arriving"
  | "watching"
  | "running-back"
  | "wrapping"
  | "entering";

/** Phases that end on a timer. `home` and `watching` end on a signal. */
export type TimedPhase = Exclude<Phase, "home" | "watching">;

export const PHASE_MS = {
  leaving: 600,
  "running-out": 1000,
  arriving: 800,
  "running-back": 1200,
  wrapping: 800,
  entering: 400,
} as const satisfies Record<TimedPhase, number>;

export function phaseDuration(phase: Phase): number | undefined {
  return phase in PHASE_MS ? PHASE_MS[phase as TimedPhase] : undefined;
}

export interface Signals {
  /** replyInProgress: the server holds an unanswered message and is reachable. */
  active: boolean;
  /** A reply the cat left to fetch has arrived (an assistant message not in `seen`). */
  arrived: boolean;
}

export interface Machine {
  phase: Phase;
  /** Assistant message ids known when the cat left. Undefined while home. */
  seen: ReadonlySet<string> | undefined;
}

export const AT_HOME: Machine = { phase: "home", seen: undefined };

function assistantIds(messages: readonly LocalMessage[]): string[] {
  return messages.filter((message) => message.role === "assistant").map((message) => message.messageId);
}

/** The cat keeps watching only while a reply is still owed and none has come. */
function stillWaiting(signals: Signals): boolean {
  return signals.active && !signals.arrived;
}

/**
 * Reacts to a change in the signals. Only `home` and `watching` listen; the
 * timed phases run to completion and read the signals at their timeout, so
 * a leap or a stride is never cut short.
 */
export function onSignals(machine: Machine, signals: Signals, messages: readonly LocalMessage[]): Machine {
  switch (machine.phase) {
    case "home":
      return signals.active ? { phase: "leaving", seen: new Set(assistantIds(messages)) } : machine;
    case "watching":
      return stillWaiting(signals) ? machine : { ...machine, phase: "running-back" };
    default:
      return machine;
  }
}

/** Advances a timed phase when its duration has elapsed. */
export function onTimeout(machine: Machine, signals: Signals): Machine {
  switch (machine.phase) {
    case "leaving":
      return { ...machine, phase: "running-out" };
    case "running-out":
      // A reply that lands this early skips the windmill: the cat wraps
      // straight round to the ring.
      return { ...machine, phase: stillWaiting(signals) ? "arriving" : "wrapping" };
    case "arriving":
      return { ...machine, phase: stillWaiting(signals) ? "watching" : "running-back" };
    case "running-back":
      return { ...machine, phase: "wrapping" };
    case "wrapping":
      return { ...machine, phase: "entering" };
    case "entering":
      return AT_HOME;
    default:
      return machine;
  }
}

/** True once an assistant message exists that was not there when the cat left. */
export function hasArrived(messages: readonly LocalMessage[], seen: Machine["seen"]): boolean {
  return seen !== undefined && assistantIds(messages).some((id) => !seen.has(id));
}

/**
 * The messages to render: while the cat is away, replies it has not yet
 * brought home stay hidden. User messages are never withheld.
 */
export function withheld(messages: readonly LocalMessage[], seen: Machine["seen"]): LocalMessage[] {
  if (seen === undefined) return [...messages];
  return messages.filter((message) => message.role !== "assistant" || seen.has(message.messageId));
}

/** Under reduced motion the cat is drawn already watching, or not at all. */
export function reducedPhase(active: boolean): Phase {
  return active ? "watching" : "home";
}
