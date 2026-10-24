import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { MIN_PASSPHRASE, submitPassphrase, untilUnlocked, vaultState, type VaultState } from "./vault";

/**
 * Shows the app once the backend's vault is open (or when it has none), and the passphrase screen when it is sealed.
 * The state is asked again when the app comes back to the front: the backend restarts sealed, and the app must not sit on a UI that cannot reach it.
 */
export function VaultGate({ children }: { children: ReactNode }) {
  const [state, setState] = useState<VaultState | "checking">("checking");

  useEffect(() => {
    const check = () => void vaultState().then((next) => setState((current) => (current === "checking" || next === "setup" || next === "locked" ? next : current)));
    check();
    const onVisible = () => document.visibilityState === "visible" && check();
    document.addEventListener("visibilitychange", onVisible);
    return () => document.removeEventListener("visibilitychange", onVisible);
  }, []);

  if (state === "checking") return <div className="min-h-dvh bg-page" />;
  if (state === "setup" || state === "locked") return <Unlock action={state === "setup" ? "setup" : "unlock"} onUnlocked={() => setState("unlocked")} />;
  return <>{children}</>;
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
