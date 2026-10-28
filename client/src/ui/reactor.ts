/**
 * The state the arc reactor draws: the assistant's presence on screen. Pure, like messages.ts, so it is testable
 * without React.
 *
 * Two kinds of state meet here. The resting ones (standby, attending, listening) come from layout booleans only,
 * through derivePosture and the composer's emptiness, so PER-32's rule holds: nothing the user typed and no reply
 * latency reaches them. The active ones (thinking, speaking, approval, offline) are the reply indicator's, as the
 * cat's trip was: they say what the turn is doing, not what the assistant makes of the user.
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

/** How fast the rings turn relative to standby. Speaking adds the model's own pace on top. */
export function spinRate(state: ReactorState, tokensPerSecond = 0): number {
  switch (state) {
    case "offline":
      return 0.15;
    case "approval":
      return 0.5;
    case "standby":
    case "attending":
      return 1;
    case "listening":
      return 1.8;
    case "thinking":
      return 4;
    case "speaking":
      return 2.5 + Math.min(3, Math.max(0, tokensPerSecond) / 20);
  }
}
