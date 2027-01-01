import { useSyncExternalStore } from "react";
import { desktop, startWork } from "./desktop";

/**
 * Restart for the stack the desktop app runs (ADR 0035). It needs no backend, so it is there when the backend is the
 * thing to restart. Hidden when no such app answers.
 */
export function RestartSection() {
  const state = useSyncExternalStore(desktop.subscribe, desktop.state, desktop.state);
  const work = useSyncExternalStore(desktop.subscribe, desktop.work, desktop.work);

  if (!state) return null;
  const restarting = work === "restarting";
  const blocked = work !== null || state.busy !== null;

  return (
    <section aria-label="Restart" className="settings-section">
      <h3 className="hud-label m-0 mb-2 text-accent">Restart</h3>
      <p id="restart-hint" className="m-0 mb-2 text-sm text-muted">
        {state.relaunchPending
          ? "A rebuilt app is waiting. Restart quits this one and opens it."
          : "Restarts the backend, the model server and the client."}
      </p>
      <button
        type="button"
        onClick={blocked ? undefined : () => startWork("restarting", state.relaunchPending ? "relaunch" : "restart")}
        aria-disabled={blocked}
        aria-busy={restarting}
        aria-describedby="restart-hint"
        className="hud-button"
      >
        {restarting && <span aria-hidden="true" className="progress-edge" />}
        <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
          <path d="M13 8a5 5 0 1 1-1.5-3.5M12 1.5V5H8.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />
        </svg>
        {restarting ? "Restarting…" : "Restart"}
      </button>
    </section>
  );
}
