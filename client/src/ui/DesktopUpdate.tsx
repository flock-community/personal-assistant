import { useCallback, useEffect, useState, useSyncExternalStore } from "react";
import { ConfirmDialog } from "./ConfirmDialog";
import { desktop, desktopPost, readDesktop, startWork } from "./desktop";
import { restoreText } from "./UpdatesSection";

export type CheckOutcome = "available" | "current" | "failed" | "busy";

const IDLE_POLL_MS = 60_000;
const WORK_POLL_MS = 2_000;
const OUTCOME_MS = 5_000;

const outcomeText: Record<CheckOutcome, string> = {
  available: "Update available",
  current: "Up to date",
  failed: "Check failed",
  busy: "Busy",
};

const outcomeTitle: Record<CheckOutcome, string> = {
  available: "Get the newest release, build it and restart",
  current: "Already up to date; check again",
  failed: "Could not check for updates; the app's log says why. Check again",
  busy: "The app is starting or updating; check again when it is done",
};

/**
 * Update for the stack the desktop app runs (ADR 0029, ADR 0035), in its window and in a browser. Hidden when no desktop
 * app answers. The outline runs only while a check or an update is under way. The header is always there, so this also
 * polls for the Restart in the settings (RestartSection) and reloads the client once it is over.
 */
export function DesktopUpdate() {
  const state = useSyncExternalStore(desktop.subscribe, desktop.state, desktop.state);
  const work = useSyncExternalStore(desktop.subscribe, desktop.work, desktop.work);
  const [outcome, setOutcome] = useState<CheckOutcome | null>(null);
  const [confirming, setConfirming] = useState(false);

  const restarting = work === "updating" || work === "restarting";

  const poll = useCallback(async () => {
    const next = await readDesktop();
    if (!next) {
      if (restarting) desktop.interrupted = true;
      else desktop.set(null);
      return;
    }
    desktop.set(next);
    if (next.busy) desktop.interrupted = true;
    else if (restarting && desktop.interrupted) location.reload();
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

  const channel = state?.channel;
  useEffect(() => setOutcome(null), [channel]);

  if (!state) return null;

  const checkNow = () => {
    setOutcome(null);
    desktop.setWork("checking");
    desktopPost("check")
      .then((response) => (response.ok ? (response.json() as Promise<{ outcome: CheckOutcome }>) : { outcome: "failed" as const }))
      .catch(() => ({ outcome: "failed" as const }))
      .then(({ outcome }) => {
        setOutcome(outcome);
        const current = desktop.state();
        if (outcome === "available" && current) desktop.set({ ...current, updateAvailable: true });
      })
      .finally(() => desktop.setWork(null));
  };

  const running = work ?? (state.busy ? "updating" : null);
  const available = state.updateAvailable;
  const availableTitle =
    channel === "latest"
      ? "Get the newest changes, build them and restart"
      : channel === "test-drive"
        ? "Get the test drive, build it and restart"
        : outcomeTitle.available;
  const restoresFrom = state.restoresFrom ?? null;
  const update = () => startWork("updating", "update");
  const updateTitle =
    running === "checking"
      ? "Checking for updates"
      : running
        ? (state.busy ?? "Updating")
        : available
          ? availableTitle
          : outcome
            ? outcomeTitle[outcome]
            : "Check for updates now";

  return (
    <>
      <button
        type="button"
        onClick={running ? undefined : available ? (restoresFrom === null ? update : () => setConfirming(true)) : checkNow}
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
      {confirming && restoresFrom !== null && (
        <ConfirmDialog label="Put your data back?" onClose={() => setConfirming(false)}>
          <p className="m-0 text-sm text-muted">{restoreText(restoresFrom)}</p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className="hud-button hud-button-danger-solid"
              onClick={() => {
                setConfirming(false);
                update();
              }}
            >
              Update
            </button>
            <button type="button" className="hud-button" onClick={() => setConfirming(false)}>
              Cancel
            </button>
          </div>
        </ConfirmDialog>
      )}
    </>
  );
}
