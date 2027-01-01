export type UpdateChannel = "stable" | "latest" | "test-drive";

/** The desktop app's control endpoint (ADR 0035), which `vite preview` proxies at /desktop. */
export type DesktopState = {
  updateAvailable: boolean;
  /**
   * Epoch seconds of the copy of the user's data that Update puts back after a test drive; null when it keeps the data.
   * Absent from an app built before the test drive.
   */
  restoresFrom?: number | null;
  relaunchPending: boolean;
  busy: string | null;
  /** Absent from an app built before the channels: Update rebuilds the client and not the app (ADR 0029). */
  channel?: UpdateChannel;
  /** The version the stack was started from; null while the app does not know it. */
  version?: { name: string; released: boolean } | null;
};

/** What this client started and has not seen end. */
export type DesktopWork = "checking" | "updating" | "restarting";

const CONFIRM = { "x-desktop-control": "1" };

export function desktopPost(path: string): Promise<Response> {
  return fetch(`/desktop/${path}`, { method: "POST", headers: CONFIRM });
}

let held: DesktopState | null = null;
let work: DesktopWork | null = null;
const listeners = new Set<() => void>();
// A poll that was under way when a channel was chosen may answer with the channel from before it.
let choices = 0;

/** The state the header and the settings share, so both change as soon as one of them learns something. */
export const desktop = {
  state: () => held,
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => void listeners.delete(listener);
  },
  set(next: DesktopState | null) {
    held = next;
    for (const listener of listeners) listener();
  },
  /** Shared, as Update is in the header and Restart in the settings: neither starts while the other runs. */
  work: () => work,
  setWork(next: DesktopWork | null) {
    work = next;
    for (const listener of listeners) listener();
  },
  /** The client restarts with the stack, so an update or relaunch is over once the app answered idle after going away. */
  interrupted: false,
};

/** Starts an update or a restart. The header polls until it is over, and then reloads the client. */
export function startWork(next: "updating" | "restarting", path: string) {
  desktop.interrupted = false;
  desktop.setWork(next);
  desktopPost(path).then(
    (response) => {
      if (!response.ok) desktop.setWork(null);
    },
    () => {
      desktop.interrupted = true;
    },
  );
}

/** Null when no desktop app answers. */
export async function readDesktop(): Promise<DesktopState | null> {
  const before = choices;
  const response = await fetch("/desktop/state", { cache: "no-store" }).catch(() => null);
  // Without the desktop app the path falls through to index.html.
  if (!response?.ok || !response.headers.get("content-type")?.includes("application/json")) return null;
  const state = (await response.json().catch(() => null)) as DesktopState | null;
  return before === choices ? state : held;
}

/** Saves the channel. False when the app did not answer or could not save it. */
export async function chooseChannel(channel: UpdateChannel): Promise<boolean> {
  choices += 1;
  try {
    const response = await desktopPost(`channel/${channel}`);
    if (!response.ok) return false;
    desktop.set((await response.json()) as DesktopState);
    return true;
  } catch {
    return false;
  } finally {
    choices += 1;
  }
}
