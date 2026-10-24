import { afterEach, describe, expect, it, vi } from "vitest";
import { idleExpired, submitPassphrase, vaultState, vaultStatus } from "./vault";

function respond(status: number, body: unknown) {
  vi.stubGlobal("fetch", vi.fn(async () => new Response(typeof body === "string" ? body : JSON.stringify(body), { status })));
}

afterEach(() => vi.unstubAllGlobals());

describe("vaultState", () => {
  it.each(["setup", "locked", "unlocked"] as const)("reads %s from the backend", async (state) => {
    respond(200, { state });
    expect(await vaultState()).toBe(state);
  });

  it("is none for a backend without a vault, which answers 404", async () => {
    respond(404, "");
    expect(await vaultState()).toBe("none");
  });

  it("is none when the backend does not answer, so the app opens from its cache", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => Promise.reject(new TypeError("offline"))));
    expect(await vaultState()).toBe("none");
  });

  it("is none for a state it does not know", async () => {
    respond(200, { state: "exploded" });
    expect(await vaultState()).toBe("none");
  });
});

describe("submitPassphrase", () => {
  it("sends the passphrase as the body, to the route of the action", async () => {
    respond(200, { state: "unlocked" });
    expect(await submitPassphrase("unlock", "correct horse battery")).toBe("ok");
    expect(fetch).toHaveBeenCalledWith("/vault/unlock", { method: "POST", body: "correct horse battery" });
  });

  it.each([
    [401, "wrong-passphrase"],
    [400, "too-short"],
    [409, "unreachable"],
  ] as const)("maps %i to %s", async (status, result) => {
    respond(status, {});
    expect(await submitPassphrase("setup", "x")).toBe(result);
  });
});

describe("vaultStatus", () => {
  it("reads how long the backend waits before it locks", async () => {
    respond(200, { state: "unlocked", idleSeconds: 900 });
    expect(await vaultStatus()).toEqual({ state: "unlocked", idleSeconds: 900 });
  });

  it("has no idle time for a locked vault", async () => {
    respond(200, { state: "locked" });
    expect(await vaultStatus()).toEqual({ state: "locked", idleSeconds: 0 });
  });
});

describe("idleExpired", () => {
  it("expires only after the idle time", () => {
    expect(idleExpired(0, 900_000, 900)).toBe(false);
    expect(idleExpired(0, 900_001, 900)).toBe(true);
  });

  it("never expires when the idle time is 0", () => {
    expect(idleExpired(0, Number.MAX_SAFE_INTEGER, 0)).toBe(false);
  });
});
