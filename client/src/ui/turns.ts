/**
 * The seam between "a reply exists on the server" and "the user sees it":
 * folding a GetSession poll's turns into what's rendered. Pulled out of
 * App.tsx so it is testable without rendering React.
 */

import type { MessageId, Turn } from "../capture/port";

export type Status = "pending" | "stored" | "answered";

export interface LocalTurn extends Turn {
  status: Status;
}

export function toLocalTurn(turn: Turn, status: Status): LocalTurn {
  return { ...turn, status };
}

/**
 * Replaces every turn the server now knows about with the server's version,
 * labelled stored/answered, and keeps only the turns still local-only (not
 * yet drained) from the previous state.
 */
export function mergeServerTurns(current: LocalTurn[], serverTurns: Turn[]): LocalTurn[] {
  const answeredIds = new Set<MessageId>(
    serverTurns.flatMap((turn) => (turn.author === "assistant" ? (turn.answers ?? []) : [])),
  );
  const merged = serverTurns.map((turn) => {
    const status: Status =
      turn.author === "assistant" ? "answered" : answeredIds.has(turn.messageId) ? "answered" : "stored";
    return toLocalTurn(turn, status);
  });

  const serverIds = new Set(merged.map((turn) => turn.messageId));
  const stillLocalOnly = current.filter((turn) => turn.status === "pending" && !serverIds.has(turn.messageId));

  return [...merged, ...stillLocalOnly].sort((a, b) => a.authoredAt.localeCompare(b.authoredAt));
}
