import type { PersistenceState } from "../capture/buffer";
import { Heron, type Posture } from "./Heron";

export type BackendStatus = { kind: "unknown" } | { kind: "unreachable" } | { kind: "reachable"; at: string };

function BackendLabel({ status }: { status: BackendStatus }) {
  switch (status.kind) {
    case "unknown":
      return null;
    case "unreachable":
      // The client knows a request failed, never why (Unreachable carries no
      // reason). Claiming ASLEEP would be a false claim under the threat model.
      return <span className="status-strip__backend-value">BACKEND — UNREACHABLE</span>;
    case "reachable":
      // "REACHABLE · HH:MM" is one nowrap unit so a shrinking row wraps
      // before "BACKEND —", never between the dot and the clock.
      return (
        <>
          BACKEND — <span className="status-strip__backend-value">REACHABLE · {status.at}</span>
        </>
      );
  }
}

export function StatusStrip({
  utteranceCount,
  backend,
  persistence,
  showHeron,
  posture,
}: {
  utteranceCount: number;
  backend: BackendStatus;
  persistence: PersistenceState;
  showHeron: boolean;
  posture: Posture;
}) {
  return (
    <>
      <div className="status-strip mono">
        <div className="status-strip__row">
          <span className="status-strip__utterances">UTTERANCES {utteranceCount}</span>
          {showHeron && (
            <span className="status-strip__heron-slot">
              <Heron posture={posture} size="small" />
            </span>
          )}
        </div>
        {backend.kind !== "unknown" && (
          <div className="status-strip__backend">
            <BackendLabel status={backend} />
          </div>
        )}
      </div>
      {persistence !== "granted" && (
        <div className="storage-warning mono">STORAGE NOT PERSISTED — THE BROWSER MAY EVICT PENDING CAPTURES</div>
      )}
    </>
  );
}
