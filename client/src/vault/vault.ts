/**
 * The unlock protocol with the backend (server/.../vault). While the vault is sealed the backend answers only
 * /vault/status, /vault/setup and /vault/unlock; the passphrase is the request body, as text. A backend without
 * a vault (development, the fake) has none of these routes, which is "none" here and changes nothing.
 */

export type VaultState = "none" | "setup" | "locked" | "unlocked";

/** The server refuses shorter ones too (UnlockGate.MIN_PASSPHRASE). */
export const MIN_PASSPHRASE = 12;

const STATUS_TIMEOUT_MS = 4000;

export interface VaultStatus {
  state: VaultState;
  /** How long the backend waits without activity before it locks; 0 is never. Only an unlocked vault says. */
  idleSeconds: number;
}

/** A backend that does not answer is not a locked one: the app opens from its cache and captures wait in the buffer. */
export async function vaultStatus(): Promise<VaultStatus> {
  try {
    const response = await fetch("/vault/status", { signal: AbortSignal.timeout(STATUS_TIMEOUT_MS) });
    if (!response.ok) return { state: "none", idleSeconds: 0 };
    const { state, idleSeconds } = (await response.json()) as { state?: string; idleSeconds?: number };
    if (state !== "setup" && state !== "locked" && state !== "unlocked") return { state: "none", idleSeconds: 0 };
    return { state, idleSeconds: typeof idleSeconds === "number" ? idleSeconds : 0 };
  } catch {
    return { state: "none", idleSeconds: 0 };
  }
}

export async function vaultState(): Promise<VaultState> {
  return (await vaultStatus()).state;
}

/** Seals the data and stops the backend; it comes back asking for the passphrase. */
export async function lockVault(): Promise<boolean> {
  try {
    return (await fetch("/vault/lock", { method: "POST" })).ok;
  } catch {
    return false;
  }
}

/** True once the user has done nothing for the idle time. 0 turns it off. */
export function idleExpired(lastActivityMs: number, nowMs: number, idleSeconds: number): boolean {
  return idleSeconds > 0 && nowMs - lastActivityMs > idleSeconds * 1000;
}

/** After a lock the backend is gone for a few seconds, then the gate answers. Resolves once it asks for a passphrase. */
export async function untilLocked(attempts = 120, intervalMs = 500): Promise<boolean> {
  for (let attempt = 0; attempt < attempts; attempt++) {
    const state = await vaultState();
    if (state === "locked" || state === "setup") return true;
    await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
  return false;
}

export type UnlockResult = "ok" | "wrong-passphrase" | "too-short" | "unreachable";

export async function submitPassphrase(action: "setup" | "unlock", passphrase: string): Promise<UnlockResult> {
  let response: Response;
  try {
    response = await fetch(`/vault/${action}`, { method: "POST", body: passphrase });
  } catch {
    return "unreachable";
  }
  if (response.ok) return "ok";
  if (response.status === 401) return "wrong-passphrase";
  if (response.status === 400) return "too-short";
  return "unreachable";
}

/**
 * After a correct passphrase the unlock screen's server hands the port to the backend, which then needs a few seconds
 * to start. Resolves true once it answers as unlocked.
 */
export async function untilUnlocked(attempts = 120, intervalMs = 500): Promise<boolean> {
  for (let attempt = 0; attempt < attempts; attempt++) {
    if ((await vaultState()) === "unlocked") return true;
    await new Promise((resolve) => setTimeout(resolve, intervalMs));
  }
  return false;
}
