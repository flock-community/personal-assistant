import type { RoundRunResult, RoundStatus } from "../capture/port";
import { formatClock } from "./Transcript";

const SKIPPED: Record<string, string> = {
  turn: "a reply is running",
  memory: "the model server is out of memory",
  "no-source": "there is nothing to read: no Vault, calendar or mail",
  running: "a Round is already running",
};

/** "Last round 14:05", or that none ran yet. */
export function lastRoundLabel(status: RoundStatus): string {
  return status.last ? `Last round ${formatClock(status.last.endedAt)}` : "No round yet";
}

/** What the brief disclosure shows: the brief, and whether the next conversation reads it. */
export function briefLabel(status: RoundStatus): { text: string; note?: string } {
  if (!status.brief) return { text: "No brief yet." };
  const written = `Written ${formatClock(status.brief.writtenAt)}`;
  return {
    text: status.brief.text,
    note: status.brief.current ? written : `${written}, on an earlier day: the assistant no longer reads it.`,
  };
}

/** What "Run now" says when it is done. */
export function runLabel(result: RoundRunResult): string {
  if (result.ran) {
    const outcome = result.round.outcome;
    if (outcome === "BRIEFED") return "The Round wrote a new brief.";
    if (outcome === "UNCHANGED") return "Nothing changed since the last brief.";
    if (outcome === "YIELDED") return "The Round gave way to a reply.";
    return "The Round wrote no brief.";
  }
  return `No Round ran: ${SKIPPED[result.skipped] ?? result.skipped}.`;
}
