import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReplyUpdate } from "./port";
import { followReplies, streamUrl } from "./reply-stream";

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
