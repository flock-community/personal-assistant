import { useEffect, useState } from "react";

type Invoke = (command: string) => Promise<unknown>;

const invoke = (globalThis as { __TAURI__?: { core: { invoke: Invoke } } }).__TAURI__?.core.invoke;

/** Desktop app only (ADR 0029). The app answers from a flag its own fetch keeps, so asking every minute costs nothing. */
export function DesktopUpdate() {
  const [available, setAvailable] = useState(false);

  useEffect(() => {
    if (!invoke) return;
    const check = () => invoke("update_available").then((answer) => setAvailable(answer === true), () => {});
    check();
    const timer = setInterval(check, 60_000);
    return () => clearInterval(timer);
  }, []);

  if (!invoke) return null;
  return available ? (
    <button type="button" onClick={() => void invoke("update")} className="hud-button min-w-11 flex-none" title="Pull the latest sources, build them and restart">
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
        <path d="M8 2v8M4.5 6.5 8 10l3.5-3.5M2.5 13.5h11" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />
      </svg>
      <span className="sr-only sm:not-sr-only">Update</span>
    </button>
  ) : (
    <button type="button" onClick={() => void invoke("relaunch")} className="hud-button hud-button-quiet min-w-11 flex-none" title="Quit and open the app again">
      <svg aria-hidden="true" viewBox="0 0 16 16" className="h-4 w-4 flex-none">
        <path d="M13 8a5 5 0 1 1-1.5-3.5M12 1.5V5H8.5" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="square" />
      </svg>
      <span className="sr-only sm:not-sr-only">Restart</span>
    </button>
  );
}
