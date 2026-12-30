import { useState } from "react";
import type { Chore } from "../capture/port";
import { choreStatus } from "./chores";

/** One "Look into this" in the Session (ADR 0100): the question, the searches, how far it is, and Stop. */
export function ChoreCard({ chore, onStop }: { chore: Chore; onStop: () => Promise<string | undefined> }) {
  const [stopping, setStopping] = useState(false);
  const [problem, setProblem] = useState<string>();
  const active = !chore.endedAt;

  async function stop() {
    setStopping(true);
    setProblem(await onStop());
    setStopping(false);
  }

  return (
    <section aria-label={`Looking into: ${chore.question}`} data-chore={chore.state} className="record flex flex-col gap-2 p-3 text-ink">
      <header className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="hud-label m-0">{active ? "Looking into" : "Looked into"}</p>
          <p className="m-0 break-words">{chore.question}</p>
        </div>
        {active && (
          <button type="button" className="hud-button flex-none" disabled={stopping} onClick={() => void stop()}>
            Stop
          </button>
        )}
      </header>
      {chore.searches.length > 0 && (
        <p className="m-0 text-sm break-words text-muted">Searches: {chore.searches.join(", ")}</p>
      )}
      <p className="m-0 text-sm break-words text-muted tabular-nums">{choreStatus(chore)}</p>
      {problem && (
        <p role="alert" className="m-0 text-sm text-danger">
          {problem}
        </p>
      )}
    </section>
  );
}
