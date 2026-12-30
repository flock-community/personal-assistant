import { describe, expect, it } from "vitest";
import { BUFFER_LIMIT, BufferFull, CaptureBuffer, persistenceKept, persistenceState } from "./buffer";

let counter = 0;
function dbName(): string {
  counter += 1;
  return `capture-buffer-test-${counter}`;
}

describe("CaptureBuffer.capture", () => {
  it("mints an id and writes the entry to IndexedDB before returning", async () => {
    const name = dbName();
    const buffer = await CaptureBuffer.open(name);

    const capture = await buffer.capture("walk the dog", {
      now: () => "2026-09-23T08:12:00Z",
      clientGroupRef: "group-1",
    });

    expect(capture.messageId).toMatch(/^[0-9a-f-]{36}$/);

    // A second instance over the same database sees the entry: the write
    // already committed, not merely scheduled, when capture() resolved.
    const reopened = await CaptureBuffer.open(name);
    const pending = await reopened.pending();
    expect(pending).toHaveLength(1);
    expect(pending[0]?.messageId).toBe(capture.messageId);
  });

  it("refuses a capture once the buffer holds its limit, and keeps what it holds", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    for (let i = 0; i < BUFFER_LIMIT; i++) {
      await buffer.capture(`capture ${i}`, { now: () => "2026-09-23T08:00:00Z", clientGroupRef: "g" });
    }

    await expect(
      buffer.capture("one too many", { now: () => "2026-09-23T09:00:00Z", clientGroupRef: "g" }),
    ).rejects.toBeInstanceOf(BufferFull);

    const pending = await buffer.pending();
    expect(pending).toHaveLength(1000);
    expect(pending.some((c) => c.text === "one too many")).toBe(false);
  });
});

describe("CaptureBuffer.pending", () => {
  it("orders entries by authoredAt", async () => {
    const buffer = await CaptureBuffer.open(dbName());

    await buffer.capture("second", { now: () => "2026-09-23T09:00:00Z", clientGroupRef: "g" });
    await buffer.capture("first", { now: () => "2026-09-23T08:00:00Z", clientGroupRef: "g" });
    await buffer.capture("third", { now: () => "2026-09-23T10:00:00Z", clientGroupRef: "g" });

    const pending = await buffer.pending();
    expect(pending.map((c) => c.text)).toEqual(["first", "second", "third"]);
  });
});

describe("CaptureBuffer.ack", () => {
  it("deletes exactly the acknowledged entries and no others", async () => {
    const buffer = await CaptureBuffer.open(dbName());

    const a = await buffer.capture("a", { now: () => "2026-09-23T08:00:00Z", clientGroupRef: "g" });
    const b = await buffer.capture("b", { now: () => "2026-09-23T08:01:00Z", clientGroupRef: "g" });
    const c = await buffer.capture("c", { now: () => "2026-09-23T08:02:00Z", clientGroupRef: "g" });

    await buffer.ack([a.messageId, c.messageId]);

    const pending = await buffer.pending();
    expect(pending.map((entry) => entry.messageId)).toEqual([b.messageId]);
  });
});

describe("CaptureBuffer restart", () => {
  it("a second instance over the same database sees entries the first wrote", async () => {
    const name = dbName();
    const first = await CaptureBuffer.open(name);
    await first.capture("survives restart", {
      now: () => "2026-09-23T08:00:00Z",
      clientGroupRef: "g",
    });

    const second = await CaptureBuffer.open(name);
    const pending = await second.pending();
    expect(pending).toHaveLength(1);
    expect(pending[0]?.text).toBe("survives restart");
  });
});

describe("persistenceState", () => {
  it("reports granted when already persisted", async () => {
    const state = await persistenceState({
      persisted: async () => true,
      persist: async () => {
        throw new Error("must not be called when already persisted");
      },
    });
    expect(state).toBe("granted");
  });

  it("reports granted when persist() succeeds", async () => {
    const state = await persistenceState({
      persisted: async () => false,
      persist: async () => true,
    });
    expect(state).toBe("granted");
  });

  it("reports denied when persist() is refused", async () => {
    const state = await persistenceState({
      persisted: async () => false,
      persist: async () => false,
    });
    expect(state).toBe("denied");
  });

  it("reports unavailable with no injected storage", async () => {
    const state = await persistenceState(undefined);
    expect(state).toBe("unavailable");
  });
});

describe("persistenceKept", () => {
  it("keeps captures when the browser persisted them or the Android app holds them", () => {
    expect(persistenceKept("granted")).toBe(true);
    expect(persistenceKept("app")).toBe(true);
    expect(persistenceKept("denied")).toBe(false);
    expect(persistenceKept("unavailable")).toBe(false);
  });
});
