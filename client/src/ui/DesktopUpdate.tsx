import { useCallback, useEffect, useRef, useState } from "react";

/** The desktop app's control endpoint (ADR 0035), which `vite preview` proxies at /desktop. */
export type DesktopState = { updateAvailable: boolean; relaunchPending: boolean; busy: string | null };
export type CheckOutcome = "available" | "current" | "failed" | "busy";
type Work = "checking" | "updating" | "restarting";

const CONFIRM = { "x-desktop-control": "1" };
const IDLE_POLL_MS = 60_000;
const WORK_POLL_MS = 2_000;
const OUTCOME_MS = 5_000;

async function readState(): Promise<DesktopState | null> {
  const response = await fetch("/desktop/state", { cache: "no-store" });
  // Without the desktop app the path falls through to index.html.
  if (!response.ok || !response.headers.get("content-type")?.includes("application/json")) return null;
  return (await response.json()) as DesktopState;
}

const outcomeText: Record<CheckOutcome, string> = {
  available: "Update available",
  current: "Up to date",
  failed: "Check failed",
  busy: "Busy",
};

const outcomeTitle: Record<CheckOutcome, string> = {
  available: "Pull the latest sources, build them and restart",
  current: "Already up to date; check again",
  failed: "Could not reach the upstream; the app's log says why. Check again",
  busy: "The app is starting or updating; check again when it is done",
};

/**
 * Update and Restart for the stack the desktop app runs (ADR 0029, ADR 0035), in its window and in a browser. Hidden
 * when no desktop app answers. The outline runs only while a check, an update or a relaunch is under way.
 */
export function DesktopUpdate() {
  const [state, setState] = useState<DesktopState | null>(null);
  const [work, setWork] = useState<Work | null>(null);
  const [outcome, setOutcome] = useState<CheckOutcome | null>(null);
  // The client restarts with the stack, so an update or relaunch is over once the app answered idle after going away.
  const interrupted = useRef(false);

  const restarting = work === "updating" || work === "restarting";

  const poll = useCallback(async () => {
    const next = await readState().catch(() => null);
    if (!next) {
      if (restarting) interrupted.current = true;
      else setState(null);
      return;
    }
    setState(next);
    if (next.busy) interrupted.current = true;
    else if (restarting && interrupted.current) location.reload();
  }, [restarting]);

  const fast = restarting || Boolean(state?.busy);
  useEffect(() => {
    void poll();
    const timer = setInterval(() => void poll(), fast ? WORK_POLL_MS : IDLE_POLL_MS);
    return () => clearInterval(timer);
  }, [poll, fast]);

  useEffect(() => {
    if (!outcome) return;
    const timer = setTimeout(() => setOutcome(null), OUTCOME_MS);
    return () => clearTimeout(timer);
  }, [outcome]);

  if (!state) return null;

  const start = (next: Work, path: string) => {
    interrupted.current = false;
    setOutcome(null);
    setWork(next);
    fetch(path, { method: "POST", headers: CONFIRM }).then(
      (response) => {
        if (!response.ok) setWork(null);
      },
      () => {
        interrupted.current = true;
      },
    );
  };

  const checkNow = () => {
    setOutcome(null);
    setWork("checking");
    fetch("/desktop/check", { method: "POST", headers: CONFIRM })
      .then((response) => (response.ok ? (response.json() as Promise<{ outcome: CheckOutcome }>) : { outcome: "failed" as const }))
      .catch(() => ({ outcome: "failed" as const }))
      .then(({ outcome }) => {
        setOutcome(outcome);
        if (outcome === "available") setState((previous) => previous && { ...previous, updateAvailable: true });
      })
      .finally(() => setWork(null));
  };

  const running = work ?? (state.busy ? "updating" : null);
  const available = state.updateAvailable;
  const updateTitle =
    running === "checking"
      ? "Checking for updates"
      : running
        ? (state.busy ?? "Updating")
        : outcome
          ? outcomeTitle[outcome]
          : available
            ? outcomeTitle.available
            : "Check for updates now";

  return (
    <>
      <button
        type="button"
        onClick={running ? undefined : available ? () => start("updating", "/desktop/update") : checkNow}
        aria-disabled={running !== null}
        aria-busy={running === "checking" || running === "updating"}
        aria-describedby={outcome ? "desktop-update-outcome" : undefined}
        className={`hud-button min-w-11 flex-none ${available ? "" : "hud-button-quiet"}`}
        title={updateTitle}
      >
        {(running === "checking" || running === "updating") && <span aria-hidden="true" className="progress-edge" />}
        <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
          <path d="M8 2v8M4.5 6.5 8 10l3.5-3.5M2.5 13.5h11" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />
        </svg>
        <span className="sr-only sm:not-sr-only">{running === "updating" ? "Updating…" : "Update"}</span>
      </button>
      <span id="desktop-update-outcome" role="status" className="sr-only">
        {outcome ? outcomeText[outcome] : ""}
      </span>
      <button
        type="button"
        onClick={running ? undefined : () => start("restarting", state.relaunchPending ? "/desktop/relaunch" : "/desktop/restart")}
        aria-disabled={running !== null}
        aria-busy={running === "restarting"}
        className="hud-button hud-button-quiet min-w-11 flex-none"
        title={running === "restarting" ? "Restarting" : state.relaunchPending ? "Quit and open the rebuilt app" : "Restart the backend, the model server and the client"}
      >
        {running === "restarting" && <span aria-hidden="true" className="progress-edge" />}
        <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
          <path d="M13 8a5 5 0 1 1-1.5-3.5M12 1.5V5H8.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />
        </svg>
        <span className="sr-only sm:not-sr-only">Restart</span>
      </button>
    </>
  );
}
