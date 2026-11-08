import { useEffect, useState } from "react";

type Invoke = (command: string) => Promise<unknown>;

const invoke = (globalThis as { __TAURI__?: { core: { invoke: Invoke } } }).__TAURI__?.core.invoke;

/** Desktop app only (ADR 0029). The app answers from flags it keeps, so asking every minute costs nothing. */
export function DesktopUpdate() {
  const [available, setAvailable] = useState(false);
  const [relaunchPending, setRelaunchPending] = useState(false);
  const [checking, setChecking] = useState(false);
  const [upToDate, setUpToDate] = useState(false);

  useEffect(() => {
    if (!invoke) return;
    const poll = () => {
      invoke("update_available").then((answer) => setAvailable(answer === true), () => {});
      invoke("relaunch_pending").then((answer) => setRelaunchPending(answer === true), () => {});
    };
    poll();
    const timer = setInterval(poll, 60_000);
    return () => clearInterval(timer);
  }, []);

  if (!invoke) return null;

  const update = () => void invoke("update");

  // A failed check (offline, or an app built before check_for_updates) still updates, as the menu's Update does.
  const checkThenUpdate = () => {
    setChecking(true);
    setUpToDate(false);
    invoke("check_for_updates")
      .then(
        (answer) => {
          if (answer === true) return update();
          setUpToDate(true);
          setTimeout(() => setUpToDate(false), 4_000);
        },
        update,
      )
      .finally(() => setChecking(false));
  };

  return (
    <>
      <button
        type="button"
        onClick={available ? update : checkThenUpdate}
        disabled={checking}
        aria-busy={checking}
        className={`hud-button min-w-11 flex-none ${available ? "" : "hud-button-quiet"}`}
        title={available ? "Pull the latest sources, build them and restart" : checking ? "Checking for updates" : upToDate ? "Already up to date" : "Check for updates and update"}
      >
        <svg aria-hidden="true" viewBox="0 0 16 16" className={`h-4 w-4 flex-none ${checking ? "animate-pulse" : ""}`}>
          <path d="M8 2v8M4.5 6.5 8 10l3.5-3.5M2.5 13.5h11" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />
        </svg>
        <span className="sr-only sm:not-sr-only">Update</span>
      </button>
      {upToDate && (
        <span role="status" className="flex-none self-center text-xs opacity-70">
          Up to date
        </span>
      )}
      {relaunchPending && (
        <button type="button" onClick={() => void invoke("relaunch")} className="hud-button hud-button-quiet min-w-11 flex-none" title="Quit and open the rebuilt app">
          <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
            <path d="M13 8a5 5 0 1 1-1.5-3.5M12 1.5V5H8.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />
          </svg>
          <span className="sr-only sm:not-sr-only">Restart</span>
        </button>
      )}
    </>
  );
}
