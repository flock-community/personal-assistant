import { createContext, useCallback, useContext, useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { MIN_PASSPHRASE, idleExpired, lockVault, submitPassphrase, untilLocked, untilUnlocked, vaultStatus, type VaultState } from "./vault";

/** What the app can do with the vault; absent when the backend has none. */
const VaultControl = createContext<{ lock: () => void } | undefined>(undefined);

export const useVaultControl = () => useContext(VaultControl);

const STATUS_CHECK_MS = 15_000;
const IDLE_CHECK_MS = 10_000;
const ACTIVITY_EVENTS = ["pointerdown", "keydown", "touchstart", "scroll"] as const;

/**
 * Shows the app once the backend's vault is open (or when it has none), and the passphrase screen when it is sealed.
 * The state is asked again now and then and when the app comes back to the front: the backend restarts sealed
 * (a lock, its own idle lock, a restart), and the app must not sit on a UI that cannot reach it.
 * It locks the vault itself after the backend's idle time without the user touching the app. The backend's own idle
 * time cannot do that alone: an open tab keeps asking it for sessions.
 */
export function VaultGate({ children }: { children: ReactNode }) {
  const [state, setState] = useState<VaultState | "checking" | "locking">("checking");
  const [idleSeconds, setIdleSeconds] = useState(0);
  const lastActivity = useRef(Date.now());
  const idleSecondsRef = useRef(0);
  idleSecondsRef.current = idleSeconds;

  const lock = useCallback(async () => {
    setState("locking");
    await lockVault();
    await untilLocked();
    setState("locked");
  }, []);

  useEffect(() => {
    const check = () =>
      void vaultStatus().then((next) => {
        if (next.state === "unlocked") setIdleSeconds(next.idleSeconds);
        setState((current) => (current === "checking" || next.state === "setup" || next.state === "locked" ? next.state : current));
      });
    check();
    const onVisible = () => {
      if (document.visibilityState !== "visible") return;
      // A tab that slept past the idle time locks now, before the check below could show its content again.
      if (idleExpired(lastActivity.current, Date.now(), idleSecondsRef.current)) void lock();
      else check();
    };
    document.addEventListener("visibilitychange", onVisible);
    const timer = setInterval(() => document.visibilityState === "visible" && check(), STATUS_CHECK_MS);
    return () => {
      document.removeEventListener("visibilitychange", onVisible);
      clearInterval(timer);
    };
  }, [lock]);

  useEffect(() => {
    if (state !== "unlocked") return;
    lastActivity.current = Date.now();
    const touch = () => (lastActivity.current = Date.now());
    ACTIVITY_EVENTS.forEach((name) => window.addEventListener(name, touch, { passive: true }));
    const timer = setInterval(() => idleExpired(lastActivity.current, Date.now(), idleSecondsRef.current) && void lock(), IDLE_CHECK_MS);
    return () => {
      ACTIVITY_EVENTS.forEach((name) => window.removeEventListener(name, touch));
      clearInterval(timer);
    };
  }, [state, lock]);

  if (state === "checking" || state === "locking") return <div className="min-h-dvh bg-page" role="status" aria-label={state === "locking" ? "Locking" : undefined} />;
  if (state === "setup" || state === "locked") return <Unlock action={state === "setup" ? "setup" : "unlock"} onUnlocked={() => setState("unlocked")} />;
  // "unlocked" has a vault to lock; "none" has not.
  return <VaultControl.Provider value={state === "unlocked" ? { lock: () => void lock() } : undefined}>{children}</VaultControl.Provider>;
}

function Unlock({ action, onUnlocked }: { action: "setup" | "unlock"; onUnlocked: () => void }) {
  const [passphrase, setPassphrase] = useState("");
  const [again, setAgain] = useState("");
  const [message, setMessage] = useState<string>();
  const [busy, setBusy] = useState(false);
  const setup = action === "setup";

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (setup && passphrase !== again) return setMessage("The two passphrases differ.");
    if (setup && passphrase.length < MIN_PASSPHRASE) return setMessage(`Use at least ${MIN_PASSPHRASE} characters.`);
    setBusy(true);
    setMessage(undefined);
    const result = await submitPassphrase(action, passphrase);
    if (result === "ok") {
      setMessage("Opening…");
      if (await untilUnlocked()) return onUnlocked();
      setMessage("The assistant did not start. Check the container logs.");
    } else {
      setMessage(
        result === "wrong-passphrase" ? "That is not the passphrase." : result === "too-short" ? `Use at least ${MIN_PASSPHRASE} characters.` : "The assistant is not reachable.",
      );
    }
    setBusy(false);
  }

  const field = "min-h-11 w-full rounded-lg border border-line bg-transparent px-3 text-base text-ink outline-none focus:ring-2 focus:ring-accent";

  return (
    <main className="flex min-h-dvh items-center justify-center bg-page px-4 text-ink">
      <form onSubmit={submit} className="flex w-full max-w-sm flex-col gap-3">
        <h1 className="text-[1.5rem] font-normal">{setup ? "Choose a passphrase" : "Unlock"}</h1>
        <p className="text-sm text-muted">
          {setup
            ? "Everything the assistant keeps is encrypted with this passphrase, and nothing can recover it. If you lose it, the data is gone."
            : "Your data is encrypted on disk. Enter the passphrase to open it."}
        </p>
        <input
          type="password"
          aria-label="Passphrase"
          autoComplete={setup ? "new-password" : "current-password"}
          autoFocus
          className={field}
          value={passphrase}
          onChange={(event) => setPassphrase(event.target.value)}
        />
        {setup && (
          <input type="password" aria-label="Passphrase again" autoComplete="new-password" className={field} value={again} onChange={(event) => setAgain(event.target.value)} />
        )}
        <button type="submit" disabled={busy || !passphrase} className="min-h-11 rounded-full bg-send px-4 text-base text-on-send disabled:opacity-60">
          {setup ? "Set passphrase" : "Unlock"}
        </button>
        <p role="status" className="min-h-5 text-sm text-muted">
          {message}
        </p>
      </form>
    </main>
  );
}
