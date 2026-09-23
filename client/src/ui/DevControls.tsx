/**
 * Dev-only strip toggling the fake backend's asleep/reachable state
 * (build-decisions.md §5). Compiled out of the production build — App only
 * renders this behind import.meta.env.DEV. The only way to reach the
 * unreachable status and the pending tray without waiting out a real
 * network failure.
 */
export function DevControls() {
  return (
    <div className="dev-controls mono">
      <button type="button" onClick={() => void fetch("/__dev/backend/asleep", { method: "POST" })}>
        BACKEND: ASLEEP
      </button>
      <button type="button" onClick={() => void fetch("/__dev/backend/reachable", { method: "POST" })}>
        BACKEND: REACHABLE
      </button>
    </div>
  );
}
