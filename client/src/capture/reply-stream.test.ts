import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReplyUpdate } from "./port";
import { followReplies, streamUrl, toReplyUpdate } from "./reply-stream";

class FakeSocket extends EventTarget {
  closed = false;
  constructor(readonly url: string) {
    super();
  }
  receive(data: unknown) {
    this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(data) }));
  }
  drop() {
    this.dispatchEvent(new Event("close"));
  }
  close() {
    this.closed = true;
  }
}

const event = (kind: string, sessionId = "s-1") => ({
  kind,
  sessionId,
  answers: ["u1"],
  text: "Hel",
  stats: { promptTokens: 10, completionTokens: 1, window: 100, tokensPerSecond: 0 },
});

const here = { protocol: "http:", host: "localhost:5173" };

describe("followReplies", () => {
  let sockets: FakeSocket[];
  const open = (url: string) => {
    const socket = new FakeSocket(url);
    sockets.push(socket);
    return socket as unknown as WebSocket;
  };

  beforeEach(() => {
    sockets = [];
    vi.useFakeTimers();
  });
  afterEach(() => vi.useRealTimers());

  it("maps each ReplyEvent of the Session to a ReplyUpdate", () => {
    const updates: ReplyUpdate[] = [];
    followReplies("s-1", (update) => updates.push(update), undefined, open, here);

    sockets[0]!.receive(event("DELTA"));
    sockets[0]!.receive(event("DELTA", "s-other"));

    expect(updates).toEqual([{ kind: "delta", answers: ["u1"], text: "Hel", stats: event("DELTA").stats }]);
  });

  it("reads a null approval, failure and shortfall as left out", () => {
    const updates: ReplyUpdate[] = [];
    followReplies("s-1", (update) => updates.push(update), undefined, open, here);

    sockets[0]!.receive(event("FAILED"));
    sockets[0]!.receive({ ...event("FAILED"), approval: null, failure: null, shortfall: null });

    expect(updates[1]).toStrictEqual(updates[0]);
  });

  it("reconnects after a dropped socket, says so on each connect, and stops when asked", () => {
    let connects = 0;
    const stop = followReplies("s-1", () => {}, () => connects++, open, here);
    sockets[0]!.dispatchEvent(new Event("open"));

    sockets[0]!.drop();
    vi.advanceTimersByTime(1_000);
    expect(sockets).toHaveLength(2);
    sockets[1]!.dispatchEvent(new Event("open"));
    expect(connects).toBe(2);

    stop();
    expect(sockets[1]!.closed).toBe(true);
    sockets[1]!.drop();
    vi.advanceTimersByTime(60_000);
    expect(sockets).toHaveLength(2);
  });

  it("uses wss behind https, as tailscale serve fronts the app", () => {
    expect(streamUrl("s 1", { protocol: "https:", host: "box.tail.ts.net" })).toBe("wss://box.tail.ts.net/sessions/s%201/stream");
    expect(streamUrl("s-1", { protocol: "http:", host: "localhost:5173" })).toBe("ws://localhost:5173/sessions/s-1/stream");
  });
});

describe("approval events", () => {
  it("carries the ApprovalRequest of an APPROVAL_NEEDED event", () => {
    const approval = {
      approvalId: "a1",
      group: "a1",
      sessionId: "s-1",
      connector: "Mailbox",
      tool: "search",
      kind: "LOOKUP",
      arguments: "{}",
      offered: ["ONCE", "DENY"],
      requestedAt: "2026-10-06T10:00:00Z",
    };
    const updates: ReplyUpdate[] = [];
    const sockets: { receive(data: unknown): void }[] = [];
    followReplies("s-1", (update) => updates.push(update), undefined, (url) => {
      const socket = new FakeSocket(url);
      sockets.push(socket);
      return socket as unknown as WebSocket;
    }, here);

    sockets[0]!.receive({ ...event("APPROVAL_NEEDED"), approval });

    expect(updates[0]).toMatchObject({ kind: "approval_needed", approval });
  });
});

describe("toReplyUpdate", () => {
  it("carries why a reply failed and what did not fit", () => {
    const update = toReplyUpdate({
      ...event("FAILED"),
      kind: "FAILED",
      text: "",
      approval: undefined,
      failure: "OUT_OF_MEMORY",
      shortfall: { model: "gemma", modelGb: 15, ceilingGb: undefined, fits: [], sizeUnknown: ["qwen"], at: "2026-11-06T13:44:25Z" },
    });
    expect(update).toMatchObject({
      kind: "failed",
      failure: "OUT_OF_MEMORY",
      shortfall: { model: "gemma", modelGb: 15, ceilingGb: undefined, fits: [], sizeUnknown: ["qwen"] },
    });
  });

  it("leaves the reason out of an event that carries none", () => {
    const update = toReplyUpdate({ ...event("FAILED"), kind: "FAILED", approval: undefined, failure: undefined, shortfall: undefined });
    expect(update.failure).toBeUndefined();
    expect(update.shortfall).toBeUndefined();
  });
});
