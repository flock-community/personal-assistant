/**
 * The unlock protocol with the backend (server/.../vault). While the vault is sealed the backend answers only
 * /vault/status, /vault/setup and /vault/unlock; the passphrase is the request body, as text. A backend without
 * a vault (development, the fake) has none of these routes, which is "none" here and changes nothing.
 */

export type VaultState = "none" | "setup" | "locked" | "unlocked";

/** The server refuses shorter ones too (UnlockGate.MIN_PASSPHRASE). */
export const MIN_PASSPHRASE = 12;

const STATUS_TIMEOUT_MS = 4000;

/** A backend that does not answer is not a locked one: the app opens from its cache and captures wait in the buffer. */
export async function vaultState(): Promise<VaultState> {
  try {
    const response = await fetch("/vault/status", { signal: AbortSignal.timeout(STATUS_TIMEOUT_MS) });
    if (!response.ok) return "none";
    const { state } = (await response.json()) as { state?: string };
    return state === "setup" || state === "locked" || state === "unlocked" ? state : "none";
  } catch {
    return "none";
  }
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
