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
    <button type="button" onClick={() => void invoke("update")} className="hud-button flex-none" title="Pull the latest sources, build them and restart">
      Update
    </button>
  ) : (
    <button type="button" onClick={() => void invoke("relaunch")} className="hud-button hud-button-quiet flex-none" title="Quit and open the app again">
      Restart
    </button>
  );
}
