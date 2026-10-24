import { afterEach, describe, expect, it, vi } from "vitest";
import { submitPassphrase, vaultState } from "./vault";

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
