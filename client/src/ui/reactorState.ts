/**
 * The state the arc reactor draws: the assistant's presence on screen. Pure, like messages.ts, so it is testable
 * without React.
 *
 * Two kinds of state meet here. The resting ones (standby, attending, listening) come from layout booleans only,
 * through derivePosture and the composer's emptiness, so PER-32's rule holds: nothing the user typed and no reply
 * latency reaches them. The active ones (thinking, speaking, approval, offline) are the reply indicator's:
 * they say what the turn is doing, not what the assistant makes of the user.
 */

import type { Posture } from "./posture";

export type ReactorState = "standby" | "attending" | "listening" | "thinking" | "speaking" | "approval" | "offline";

export interface ReactorSignals {
  /** The last request to the backend failed. */
  unreachable: boolean;
  /** A request in the Session on screen waits for the user's answer (ADR 0020). */
  awaitingApproval: boolean;
  /** Text of a reply the model is still writing is on screen. */
  streaming: boolean;
  /** replyInProgress: the backend holds a Message it has not answered. */
  replying: boolean;
  composerHasText: boolean;
  posture: Posture;
}

/** The most urgent signal wins: the user must see a lost link or a waiting request before anything else. */
export function deriveReactorState(signals: ReactorSignals): ReactorState {
  if (signals.unreachable) return "offline";
  if (signals.awaitingApproval) return "approval";
  if (signals.streaming) return "speaking";
  if (signals.replying) return "thinking";
  if (signals.composerHasText) return "listening";
  return signals.posture === "WAITING" ? "standby" : "attending";
}

export const REACTOR_LABEL: Record<ReactorState, string> = {
  standby: "Standby",
  attending: "Online",
  listening: "Listening",
  thinking: "Processing",
  speaking: "Transmitting",
  approval: "Authorization required",
  offline: "Link lost",
};

/**
 * How fast the rings turn, relative to their durations in app.css: at rest a slow spin the user can see, and while
 * speaking the model's own pace on top. ReactorView.kt in the Android app keeps the same rates.
 */
export function spinRate(state: ReactorState, tokensPerSecond = 0): number {
  switch (state) {
    case "offline":
      return 0.15;
    case "approval":
      return 0.5;
    case "standby":
    case "attending":
      return 2;
    case "listening":
      return 2.6;
    case "thinking":
      return 4;
    case "speaking":
      return 2.5 + Math.min(3, Math.max(0, tokensPerSecond) / 20);
  }
}

/** How fast the core and halo breathe. At rest they stay calm while the rings spin; otherwise they keep the rings' pace. */
export function breathRate(state: ReactorState, tokensPerSecond = 0): number {
  return state === "standby" || state === "attending" ? 0.5 : spinRate(state, tokensPerSecond);
}
