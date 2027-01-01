/**
 * The reply the model is still writing, as the transcript shows it (docs/spec/streaming.md). Pure, like messages.ts,
 * so it is testable without React.
 */

import type { FailureReason, MemoryShortfall, MessageId, ReplyStats, ReplyUpdate } from "../capture/port";
import type { LocalMessage } from "./messages";

export interface Draft {
  answers: MessageId[];
  text: string;
  /** The reply is stored; the draft stays until the stored reply is on screen. */
  done: boolean;
}

function sameReply(draft: Draft | undefined, answers: MessageId[]): draft is Draft {
  return draft !== undefined && draft.answers.length === answers.length && draft.answers.every((id, i) => id === answers[i]);
}

export function applyReplyUpdate(draft: Draft | undefined, update: ReplyUpdate): Draft | undefined {
  switch (update.kind) {
    case "snapshot":
      return { answers: update.answers, text: update.text, done: false };
    case "delta":
      // A delta of another reply starts a new draft: the previous one's "done" was missed.
      return sameReply(draft, update.answers)
        ? { ...draft, text: draft.text + update.text }
        : { answers: update.answers, text: update.text, done: false };
    case "done":
      return { answers: update.answers, text: update.text, done: true };
    case "approval_needed":
      // The turn ended without a reply: what streamed of it is void, like a failed one.
      return undefined;
    case "failed":
      return sameReply(draft, update.answers) ? undefined : draft;
  }
}

/** A reply that failed before it was stored, as the stream said it (ADR 0052). */
export interface FailedTurn {
  answers: MessageId[];
  failure?: FailureReason;
  shortfall?: MemoryShortfall;
  /** Why the last retry or switch did not go through. */
  problem?: string;
}

/** What a FAILED makes of the failure on screen. */
export function failedTurn(current: FailedTurn | undefined, update: ReplyUpdate): FailedTurn {
  // A reconnect tells of a lost reply again, without the reason: what the device knows of it stays.
  if (current && update.failure === "OTHER" && update.answers.every((id) => current.answers.includes(id))) return current;
  return {
    // Stop on this device already left out every Message it found unanswered, the queued ones too.
    answers:
      update.failure === "CANCELLED" && current?.failure === "CANCELLED"
        ? [...new Set([...current.answers, ...update.answers])]
        : update.answers,
    failure: update.failure,
    shortfall: update.shortfall,
  };
}

/**
 * On (re)connecting, a draft still being written is dropped: a snapshot follows if the reply is still being written,
 * and none if it failed or was stored while the socket was down. A stored one then arrives through the poll.
 */
export function onReconnect(draft: Draft | undefined): Draft | undefined {
  return draft?.done ? draft : undefined;
}

/** The draft shows until a reply to the same messages is on screen, so the text never blinks out in between. */
export function showsDraft(draft: Draft | undefined, visible: LocalMessage[]): draft is Draft {
  if (!draft || draft.text === "") return false;
  // What came of a change a Scheduled Task asked for answers no Message (ADR 0104), so its text tells it is there.
  const stored = (message: LocalMessage) =>
    draft.answers.length === 0
      ? (message.answers ?? []).length === 0 && message.text === draft.text
      : (message.answers ?? []).some((id) => draft.answers.includes(id));
  return !visible.some((message) => message.role === "assistant" && stored(message));
}

/** The meters: how full the context window is, and how fast the model writes. */
export interface Meters {
  /** 0 to 100. */
  contextPercent: number;
  tokensPerSecond: number;
}

export function meters(stats: ReplyStats): Meters | undefined {
  if (stats.window <= 0) return undefined;
  return {
    contextPercent: Math.min(100, Math.round((100 * stats.promptTokens) / stats.window)),
    tokensPerSecond: Math.round(stats.tokensPerSecond),
  };
}

/** Eight cells, as maat draws it: filled up to the share of the window the prompt takes. */
export const CONTEXT_CELLS = 8;

export function filledCells(contextPercent: number, cells = CONTEXT_CELLS): number {
  return Math.min(cells, Math.round((contextPercent * cells) / 100));
}

/** maat's thresholds: calm below half, a warning from half, full from 80%. */
export function contextLevel(contextPercent: number): "ok" | "filling" | "full" {
  return contextPercent >= 80 ? "full" : contextPercent >= 50 ? "filling" : "ok";
}
