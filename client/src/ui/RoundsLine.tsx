import { useEffect, useId, useState } from "react";
import type { RoundRunResult, RoundStatus } from "../capture/port";
import { briefLabel, lastRoundLabel, runLabel } from "./rounds";

export interface RoundActions {
  onStatus: () => Promise<RoundStatus>;
  onRun: () => Promise<RoundRunResult>;
}

/** One read-only line under the Rounds settings (ADR 0040): when the last Round ran, its brief, and "Run now". */
export function RoundsLine({ onStatus, onRun }: RoundActions) {
  const [status, setStatus] = useState<RoundStatus | undefined>(undefined);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState<string | undefined>(undefined);
  const briefId = useId();

  useEffect(() => {
    let live = true;
    onStatus()
      .then((loaded) => live && setStatus(loaded))
      .catch(() => live && setSaid("Could not read the Rounds."));
    return () => {
      live = false;
    };
  }, [onStatus]);

  async function run() {
    setBusy(true);
    setSaid(undefined);
    try {
      setSaid(runLabel(await onRun()));
      setStatus(await onStatus());
    } catch {
      setSaid("Could not run a Round.");
    } finally {
      setBusy(false);
    }
  }

  const brief = status && briefLabel(status);
  return (
    <div aria-label="Last round" className="mt-2 text-sm">
      <p className="m-0 flex flex-wrap items-center gap-2 text-muted">
        <span>{status ? lastRoundLabel(status) : "Loading…"}</span>
        <span aria-hidden="true">·</span>
        <button type="button" aria-expanded={open} aria-controls={briefId} disabled={!status} onClick={() => setOpen(!open)} className="hud-button">
          View brief
        </button>
        <button type="button" disabled={busy} onClick={() => void run()} className="hud-button">
          Run now
        </button>
        <span aria-live="polite">{said}</span>
      </p>
      {open && brief && (
        <div id={briefId} className="mt-2">
          <p className="m-0 whitespace-pre-wrap text-ink">{brief.text}</p>
          {brief.note && <p className="m-0 mt-1 text-xs text-muted">{brief.note}</p>}
        </div>
      )}
    </div>
  );
}
