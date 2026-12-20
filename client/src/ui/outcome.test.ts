import { describe, expect, it, vi } from "vitest";
import { BackendRejected, Unreachable } from "../capture/port";
import { outcomeOf } from "./outcome";

describe("outcomeOf", () => {
  it("returns ok on success", async () => {
    const call = outcomeOf(vi.fn());
    expect(await call(() => Promise.resolve(42), "unreachable")).toEqual({ ok: true, value: 42 });
  });

  it("calls onUnreachable and returns the sentence on Unreachable", async () => {
    const onUnreachable = vi.fn();
    const call = outcomeOf(onUnreachable);
    const result = await call(() => Promise.reject(new Unreachable()), "gone");
    expect(onUnreachable).toHaveBeenCalledOnce();
    expect(result).toEqual({ ok: false, problem: "gone" });
  });

  it("returns problem and code on BackendRejected", async () => {
    const call = outcomeOf(vi.fn());
    const result = await call(
      () => Promise.reject(new BackendRejected("bad-input", "Bad input")),
      "unreachable",
    );
    expect(result).toEqual({ ok: false, problem: "Bad input", code: "bad-input" });
  });

  it("applies mapRejected when provided", async () => {
    const call = outcomeOf(vi.fn());
    const result = await call(
      () => Promise.reject(new BackendRejected("bad-input", "Bad input")),
      "unreachable",
      (e) => `Mapped: ${e.message}`,
    );
    expect(result).toEqual({ ok: false, problem: "Mapped: Bad input", code: "bad-input" });
  });

  it("rethrows other errors", async () => {
    const call = outcomeOf(vi.fn());
    const error = new Error("unexpected");
    await expect(call(() => Promise.reject(error), "unreachable")).rejects.toBe(error);
  });
});
