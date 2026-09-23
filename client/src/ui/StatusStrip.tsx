import type { PersistenceState } from "../capture/buffer";
import { Heron, type Posture } from "./Heron";

export type BackendStatus = { kind: "unknown" } | { kind: "unreachable" } | { kind: "reachable"; at: string };

function backendLabel(status: BackendStatus): string | undefined {
  switch (status.kind) {
    case "unknown":
      return undefined;
    case "unreachable":
      // The client knows a request failed, never why (Unreachable carries no
      // reason). Claiming ASLEEP would be a false claim under the threat model.
      return "BACKEND — UNREACHABLE";
    case "reachable":
      return `BACKEND — REACHABLE · ${status.at}`;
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
  const label = backendLabel(backend);

  return (
    <>
      <div className="status-strip mono">
        <span className="status-strip__utterances">UTTERANCES {utteranceCount}</span>
        {label && <span className="status-strip__backend">{label}</span>}
        {showHeron && (
          <span className="status-strip__heron-slot">
            <Heron posture={posture} />
          </span>
        )}
      </div>
      {persistence !== "granted" && (
        <div className="storage-warning mono">STORAGE NOT PERSISTED — THE BROWSER MAY EVICT PENDING CAPTURES</div>
      )}
    </>
  );
}
