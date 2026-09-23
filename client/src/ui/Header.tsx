import { Cat } from "./Cat";
import { Plate } from "./Plate";
import type { Posture } from "./posture";

export type BackendStatus = { kind: "unknown" } | { kind: "unreachable" } | { kind: "reachable"; at: string };

function BackendPlate({ status }: { status: BackendStatus }) {
  switch (status.kind) {
    case "unknown":
      return null;
    case "unreachable":
      // The client knows a request failed, never why (Unreachable carries no
      // reason). Claiming ASLEEP would be a false claim under the threat model.
      // Capped and wrapped to two lines at 390px so the plate can't crowd the
      // title into a heavy truncation — the plate is the one allowed to wrap.
      return <Plate className="max-w-28 shrink-0 leading-tight">Backend — Unreachable</Plate>;
    case "reachable":
      return (
        <Plate className="max-w-28 shrink-0 leading-tight">
          Reachable {status.at}
        </Plate>
      );
  }
}

export function Header({
  showCat,
  posture,
  backend,
}: {
  showCat: boolean;
  posture: Posture;
  backend: BackendStatus;
}) {
  return (
    <div className="flex flex-none items-center justify-between gap-3 border-b-2 border-chrome px-4 py-3">
      <div className="flex min-w-0 items-center gap-2">
        {showCat && <Cat posture={posture} size="medallion" />}
        <h1 className="truncate text-xl font-bold text-ink">Personal Assistant</h1>
      </div>
      <BackendPlate status={backend} />
    </div>
  );
}
