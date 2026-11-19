import { describe, expect, it, vi } from "vitest";
import { openDB } from "idb";
import { CaptureBuffer } from "./buffer";
import { drain, settled, type DrainTransport } from "./drain";
import { BackendRejected, Unreachable, type Batch, type Receipt } from "./port";

let counter = 0;
function dbName(): string {
  counter += 1;
  return `drain-test-${counter}`;
}

function fixedClock(iso: string) {
  return () => iso;
}

describe("drain", () => {
  it("groups pending captures by sessionId/clientGroupRef, one batch per group", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    await buffer.capture("a1", { now: fixedClock("2026-09-23T08:00:00Z"), clientGroupRef: "group-a" });
    await buffer.capture("a2", { now: fixedClock("2026-09-23T08:01:00Z"), clientGroupRef: "group-a" });
    await buffer.capture("b1", { now: fixedClock("2026-09-23T08:02:00Z"), sessionId: "session-b" });

    const seen: Batch[] = [];
    const transport: DrainTransport = {
      postMessages: vi.fn(async (batch: Batch): Promise<Receipt> => {
        seen.push(batch);
        return { sessionId: batch.sessionId ?? "minted-session", accepted: batch.messages.map((m) => m.messageId) };
      }),
    };

    await drain(buffer, transport);

    expect(transport.postMessages).toHaveBeenCalledTimes(2);
    const groupA = seen.find((b) => b.clientGroupRef === "group-a");
    expect(groupA?.messages.map((m) => m.text)).toEqual(["a1", "a2"]);
    const groupB = seen.find((b) => b.sessionId === "session-b");
    expect(groupB?.messages.map((m) => m.text)).toEqual(["b1"]);
  });

  it("sends each capture in the mode it was made in", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    await buffer.capture("passport, dentist, tyres", { now: fixedClock("2026-09-23T08:00:00Z"), mode: "BRAINDUMP" });
    await buffer.capture("move by june", { now: fixedClock("2026-09-23T08:00:30Z"), mode: "PLAN" });
    await buffer.capture("what do you think?", { now: fixedClock("2026-09-23T08:01:00Z") });

    const seen: Batch[] = [];
    await drain(buffer, {
      postMessages: async (batch: Batch): Promise<Receipt> => {
        seen.push(batch);
        return { sessionId: "minted-session", accepted: batch.messages.map((m) => m.messageId) };
      },
    });

    expect(seen.flatMap((b) => b.messages).map((m) => [m.text, m.mode])).toEqual([
      ["passport, dentist, tyres", "BRAINDUMP"],
      ["move by june", "PLAN"],
      ["what do you think?", undefined],
    ]);
  });

  it("sends a capture buffered with the old braindump flag as a braindump message", async () => {
    const name = dbName();
    const buffer = await CaptureBuffer.open(name);
    const old = await buffer.capture("tyres", { now: fixedClock("2026-09-23T08:00:00Z") });
    // A capture written before Modes existed (ADR 0042): it has the flag and no mode.
    const raw = await openDB(name, 1);
    await raw.put("pending", { ...old, braindump: true });
    raw.close();

    const seen: Batch[] = [];
    await drain(buffer, {
      postMessages: async (batch: Batch): Promise<Receipt> => {
        seen.push(batch);
        return { sessionId: "minted-session", accepted: batch.messages.map((m) => m.messageId) };
      },
    });

    expect(seen[0]?.messages[0]).toMatchObject({ text: "tyres", mode: "BRAINDUMP" });
    expect(seen[0]?.messages[0]).not.toHaveProperty("braindump");
  });

  it("on receipt, acks the group and rewrites its remaining entries with the returned sessionId", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    const first = await buffer.capture("keep captures cheap", {
      now: fixedClock("2026-09-23T08:00:00Z"),
      clientGroupRef: "group-a",
    });
    const second = await buffer.capture("second thought", {
      now: fixedClock("2026-09-23T08:01:00Z"),
      clientGroupRef: "group-a",
    });

    const transport: DrainTransport = {
      postMessages: async (batch: Batch): Promise<Receipt> => ({
        sessionId: "minted-session",
        accepted: [batch.messages[0]!.messageId],
      }),
    };

    await drain(buffer, transport);

    const pending = await buffer.pending();
    expect(pending.map((c) => c.messageId)).toEqual([second.messageId]);
    expect(pending[0]?.sessionId).toBe("minted-session");
    expect(pending[0]?.clientGroupRef).toBeUndefined();
    expect(first.messageId).not.toBe(second.messageId); // sanity: two distinct captures were made
  });

  it("on Unreachable, leaves the buffer completely untouched and reports it in the result", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    await buffer.capture("stranded", { now: fixedClock("2026-09-23T08:00:00Z"), clientGroupRef: "group-a" });
    const before = await buffer.pending();

    const transport: DrainTransport = {
      postMessages: async () => {
        throw new Unreachable();
      },
    };

    const result = await drain(buffer, transport);

    expect(result).toEqual({ receipts: [], unreachable: true, rejected: false });
    const after = await buffer.pending();
    expect(after).toEqual(before);
  });

  it("on BackendRejected, keeps that group's captures, still sends the other groups, and reports it", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    const rejected = await buffer.capture("to a lost session", {
      now: fixedClock("2026-09-23T08:00:00Z"),
      sessionId: "lost-session",
    });
    await buffer.capture("to a live session", { now: fixedClock("2026-09-23T08:01:00Z"), sessionId: "session-1" });

    const transport: DrainTransport = {
      postMessages: async (batch: Batch): Promise<Receipt> => {
        if (batch.sessionId === "lost-session") throw new BackendRejected("unknown-session");
        return { sessionId: "session-1", accepted: batch.messages.map((m) => m.messageId) };
      },
    };

    const result = await drain(buffer, transport);

    expect(result.rejected).toBe(true);
    expect(result.receipts.map((r) => r.sessionId)).toEqual(["session-1"]);
    expect((await buffer.pending()).map((c) => c.messageId)).toEqual([rejected.messageId]);
  });

  it("single-flight: a second drain while one is running does not double-send", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    await buffer.capture("only once", { now: fixedClock("2026-09-23T08:00:00Z"), clientGroupRef: "group-a" });

    let resolvePost!: (receipt: Receipt) => void;
    const postMessages = vi.fn(
      () =>
        new Promise<Receipt>((resolve) => {
          resolvePost = resolve;
        }),
    );
    const transport: DrainTransport = { postMessages };

    const firstCall = drain(buffer, transport);
    const secondCall = drain(buffer, transport);

    await vi.waitFor(() => expect(postMessages).toHaveBeenCalledTimes(1));
    resolvePost({ sessionId: "session-1", accepted: [] });
    await Promise.all([firstCall, secondCall]);

    expect(postMessages).toHaveBeenCalledTimes(1);
  });

  it("sends a capture made while a drain is running before that drain settles", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    await buffer.capture("first", { now: fixedClock("2026-09-23T08:00:00Z"), sessionId: "session-1" });

    const sent: string[] = [];
    let resolveFirstPost!: () => void;
    const transport: DrainTransport = {
      postMessages: vi.fn(async (batch: Batch): Promise<Receipt> => {
        if (sent.length === 0) await new Promise<void>((resolve) => (resolveFirstPost = resolve));
        sent.push(...batch.messages.map((m) => m.text));
        return { sessionId: "session-1", accepted: batch.messages.map((m) => m.messageId) };
      }),
    };

    const firstCall = drain(buffer, transport);
    await vi.waitFor(() => expect(transport.postMessages).toHaveBeenCalledTimes(1));
    await buffer.capture("second", { now: fixedClock("2026-09-23T08:01:00Z"), sessionId: "session-1" });
    const secondCall = drain(buffer, transport);
    resolveFirstPost();
    await Promise.all([firstCall, secondCall]);

    expect(sent).toEqual(["first", "second"]);
    expect(await buffer.pending()).toEqual([]);
  });

  it("a retry reuses the same messageId, never a fresh one", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    const capture = await buffer.capture("retry me", {
      now: fixedClock("2026-09-23T08:00:00Z"),
      clientGroupRef: "group-a",
    });

    const attempts: string[][] = [];
    let fail = true;
    const transport: DrainTransport = {
      postMessages: async (batch: Batch): Promise<Receipt> => {
        attempts.push(batch.messages.map((m) => m.messageId));
        if (fail) {
          fail = false;
          throw new Unreachable();
        }
        return { sessionId: "session-1", accepted: batch.messages.map((m) => m.messageId) };
      },
    };

    await drain(buffer, transport);
    await drain(buffer, transport);

    expect(attempts).toEqual([[capture.messageId], [capture.messageId]]);
  });

  it("settled waits for the drain under way and sends nothing itself", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    await buffer.capture("on its way", { now: fixedClock("2026-09-23T08:00:00Z"), sessionId: "s" });
    let release!: () => void;
    const transport: DrainTransport = {
      postMessages: vi.fn(
        (batch: Batch) =>
          new Promise<Receipt>((resolve) => {
            release = () => resolve({ sessionId: "s", accepted: batch.messages.map((m) => m.messageId) });
          }),
      ),
    };
    const running = drain(buffer, transport);
    await vi.waitFor(() => expect(transport.postMessages).toHaveBeenCalledTimes(1));
    await buffer.capture("made meanwhile", { now: fixedClock("2026-09-23T08:01:00Z"), sessionId: "s" });

    let done = false;
    const waiting = settled(buffer).then(() => {
      done = true;
    });
    await Promise.resolve();
    expect(done).toBe(false);
    release();
    await waiting;
    await running;

    expect(transport.postMessages).toHaveBeenCalledTimes(1);
    expect((await buffer.pending()).map((c) => c.text)).toEqual(["made meanwhile"]);
    await settled(buffer);
  });

  it("uploads a capture's files before the batch that names them, and sends them with the message", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    const attachment = { attachmentId: "a-1", name: "cat.png", mediaType: "image/png", size: 3, blob: new Blob(["png"]) };
    await buffer.capture("look", { now: fixedClock("2026-09-23T08:00:00Z"), attachments: [attachment] });
    const calls: string[] = [];
    const seen: Batch[] = [];

    const result = await drain(buffer, {
      uploadAttachment: async (a) => {
        calls.push(`upload ${a.attachmentId}`);
        return { attachmentId: a.attachmentId, name: a.name, mediaType: a.mediaType, size: a.size, kind: "IMAGE" };
      },
      postMessages: async (batch: Batch): Promise<Receipt> => {
        calls.push("post");
        seen.push(batch);
        return { sessionId: "s", accepted: batch.messages.map((m) => m.messageId) };
      },
    });

    expect(calls).toEqual(["upload a-1", "post"]);
    expect(seen[0]?.messages[0]?.attachments?.map((a) => a.attachmentId)).toEqual(["a-1"]);
    expect(result.rejected).toBe(false);
    expect(await buffer.pending()).toEqual([]);
  });

  it("keeps a capture whose file the backend refused, and posts nothing of it", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    const attachment = { attachmentId: "a-2", name: "big.mp4", mediaType: "video/mp4", size: 3, blob: new Blob(["mp4"]) };
    await buffer.capture("watch", { now: fixedClock("2026-09-23T08:00:00Z"), attachments: [attachment] });
    const postMessages = vi.fn();

    const result = await drain(buffer, {
      uploadAttachment: async () => {
        throw new BackendRejected("attachment-too-large");
      },
      postMessages,
    });

    expect(result.rejected).toBe(true);
    expect(postMessages).not.toHaveBeenCalled();
    expect((await buffer.pending()).map((c) => c.text)).toEqual(["watch"]);
  });

  it("does not hold back the session's later messages behind a file the backend refused", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    const attachment = { attachmentId: "a-3", name: "big.mp4", mediaType: "video/mp4", size: 3, blob: new Blob(["mp4"]) };
    await buffer.capture("watch", { now: fixedClock("2026-09-23T08:00:00Z"), sessionId: "s", attachments: [attachment] });
    await buffer.capture("and later this", { now: fixedClock("2026-09-23T08:01:00Z"), sessionId: "s" });
    const posted: string[] = [];

    await drain(buffer, {
      uploadAttachment: async () => {
        throw new BackendRejected("attachment-too-large");
      },
      postMessages: async (batch: Batch): Promise<Receipt> => {
        posted.push(...batch.messages.map((m) => m.text));
        return { sessionId: "s", accepted: batch.messages.map((m) => m.messageId) };
      },
    });

    expect(posted).toContain("and later this");
    expect((await buffer.pending()).map((c) => c.text)).toEqual(["watch"]);
  });

  it("sends a session's messages one by one when the backend refuses the batch for a file it names", async () => {
    const buffer = await CaptureBuffer.open(dbName());
    const attachment = { attachmentId: "a-4", name: "gone.png", mediaType: "image/png", size: 3, blob: new Blob(["png"]) };
    await buffer.capture("look", { now: fixedClock("2026-09-23T08:00:00Z"), sessionId: "s", attachments: [attachment] });
    await buffer.capture("and this", { now: fixedClock("2026-09-23T08:01:00Z"), sessionId: "s" });
    const posted: string[] = [];

    const result = await drain(buffer, {
      uploadAttachment: async (a) => ({ attachmentId: a.attachmentId, name: a.name, mediaType: a.mediaType, size: a.size, kind: "IMAGE" }),
      postMessages: async (batch: Batch): Promise<Receipt> => {
        if (batch.messages.some((m) => m.attachments?.length)) throw new BackendRejected("invalid-attachments");
        posted.push(...batch.messages.map((m) => m.text));
        return { sessionId: "s", accepted: batch.messages.map((m) => m.messageId) };
      },
    });

    expect(result.rejected).toBe(true);
    expect(posted).toEqual(["and this"]);
    expect((await buffer.pending()).map((c) => c.text)).toEqual(["look"]);
  });
});
